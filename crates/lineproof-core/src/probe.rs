//! Concurrent unprivileged 5-layer probing engine with DNS wire framing and jitter tracking.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::task::JoinSet;

use crate::blame::{evaluate_with_thresholds, sanitize_ms, BlameThresholds};
use crate::model::{
    now_utc_ms, AnycastTargetResult, BlameVerdict, NewProbeSample, ProbeSample, ProbeSnapshot,
};
use crate::platform::{native_platform, BoxFuture, NetworkTopology, PlatformNetwork};
use crate::store::{Store, StoreError};

/// Default anycast consensus targets used for upstream backbone attribution.
pub const DEFAULT_ANYCAST_TARGETS: [&str; 3] = ["1.1.1.1:443", "8.8.8.8:443", "9.9.9.9:443"];
/// Candidate TCP ports probed in parallel on routers and ISP hops (accepts connect or RST).
pub const DEFAULT_HOP_PORTS: [u16; 3] = [443, 80, 53];
/// Default direct DNS server used to contrast against the OS system resolver.
pub const DEFAULT_DIRECT_DNS_SERVER: &str = "1.1.1.1:53";
/// Default hostname queried on both system and direct DNS paths.
pub const DEFAULT_DNS_PROBE_HOST: &str = "example.com";

const DNS_HEADER_LEN: usize = 12;
const DNS_FLAG_QR: u16 = 0x8000;
const DNS_FLAG_TC: u16 = 0x0200;
const DNS_FLAG_RD: u16 = 0x0100;
const DNS_RCODE_MASK: u16 = 0x000f;
const DNS_TYPE_A: u16 = 1;
const DNS_CLASS_IN: u16 = 1;
const MAX_UDP_DNS_RESPONSE: usize = 4096;
const ISP_HOP_RETRY_INTERVAL_MS: i64 = 30_000;

/// Unprivileged probe transport injectable for deterministic testing.
pub trait ProbeTransport: Send + Sync {
    /// Measures TCP handshake RTT to a target; requires an established connection (no RST).
    fn probe_tcp_connect(
        &self,
        addr: SocketAddr,
        timeout: Duration,
    ) -> BoxFuture<'_, Option<f64>>;

    /// Races candidate TCP ports on a router or ISP hop, accepting either connect or TCP RST.
    fn probe_hop_tcp(
        &self,
        ip: IpAddr,
        ports: &[u16],
        timeout: Duration,
    ) -> BoxFuture<'_, Option<f64>>;

    /// Measures OS system resolver latency for `hostname`.
    fn probe_system_dns(
        &self,
        hostname: &str,
        timeout: Duration,
    ) -> BoxFuture<'_, Option<f64>>;

    /// Measures direct UDP/TCP RFC 1035 DNS A-record query latency against `server`.
    fn probe_direct_dns(
        &self,
        server: SocketAddr,
        hostname: &str,
        timeout: Duration,
    ) -> BoxFuture<'_, Option<f64>>;
}

/// Configuration for the 5-layer probing engine.
#[derive(Debug, Clone)]
pub struct ProbeConfig {
    pub anycast_targets: Vec<SocketAddr>,
    pub hop_ports: Vec<u16>,
    pub direct_dns_server: SocketAddr,
    pub dns_probe_host: String,
    pub probe_timeout: Duration,
    pub hop_discovery_timeout: Duration,
    pub isp_hop_refresh_interval: Duration,
    pub jitter_window: usize,
    pub thresholds: BlameThresholds,
}

impl Default for ProbeConfig {
    fn default() -> Self {
        let anycast_targets = DEFAULT_ANYCAST_TARGETS
            .iter()
            .filter_map(|s| s.parse::<SocketAddr>().ok())
            .collect();
        let direct_dns_server = DEFAULT_DIRECT_DNS_SERVER
            .parse::<SocketAddr>()
            .unwrap_or_else(|_| SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 53));
        Self {
            anycast_targets,
            hop_ports: DEFAULT_HOP_PORTS.to_vec(),
            direct_dns_server,
            dns_probe_host: DEFAULT_DNS_PROBE_HOST.to_owned(),
            probe_timeout: Duration::from_millis(1_500),
            hop_discovery_timeout: Duration::from_millis(3_000),
            isp_hop_refresh_interval: Duration::from_secs(300),
            jitter_window: 10,
            thresholds: BlameThresholds::default(),
        }
    }
}

/// Complete output of one 5-layer probe tick.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeTickResult {
    pub topology: NetworkTopology,
    pub snapshot: ProbeSnapshot,
    pub verdict: BlameVerdict,
}

/// Parsed RFC 1035 response header summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsResponseStatus {
    Ok,
    Truncated,
    ErrorCode(u16),
}

/// Default unprivileged Tokio socket transport.
#[derive(Debug)]
pub struct TokioProbeTransport {
    next_txid: AtomicU16,
}

impl Default for TokioProbeTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl TokioProbeTransport {
    /// Creates a new transport with an atomic DNS transaction ID counter seeded from CSPRNG.
    pub fn new() -> Self {
        let mut seed_bytes = [0u8; 2];
        let seed = if getrandom::getrandom(&mut seed_bytes).is_ok() {
            u16::from_ne_bytes(seed_bytes).max(1)
        } else {
            1
        };
        Self {
            next_txid: AtomicU16::new(seed),
        }
    }

    fn alloc_txid(&self) -> u16 {
        self.next_txid.fetch_add(1, Ordering::Relaxed)
    }
}

impl ProbeTransport for TokioProbeTransport {
    fn probe_tcp_connect(
        &self,
        addr: SocketAddr,
        timeout: Duration,
    ) -> BoxFuture<'_, Option<f64>> {
        Box::pin(async move {
            let start = Instant::now();
            match tokio::time::timeout(timeout, TcpStream::connect(addr)).await {
                Ok(Ok(stream)) => {
                    let elapsed = duration_ms(start.elapsed());
                    drop(stream);
                    Some(elapsed)
                }
                _ => None,
            }
        })
    }

    fn probe_hop_tcp(
        &self,
        ip: IpAddr,
        ports: &[u16],
        timeout: Duration,
    ) -> BoxFuture<'_, Option<f64>> {
        let ports = ports.to_vec();
        Box::pin(async move {
            if ports.is_empty() {
                return None;
            }
            let mut set = JoinSet::new();
            for port in ports {
                let addr = SocketAddr::new(ip, port);
                set.spawn(async move {
                    let start = Instant::now();
                    match TcpStream::connect(addr).await {
                        Ok(stream) => {
                            let elapsed = duration_ms(start.elapsed());
                            drop(stream);
                            Some(elapsed)
                        }
                        // An immediate TCP RST proves the hop is alive even with management ports closed.
                        Err(err) if err.kind() == ErrorKind::ConnectionRefused => {
                            Some(duration_ms(start.elapsed()))
                        }
                        Err(_) => None,
                    }
                });
            }

            let winner = tokio::time::timeout(timeout, async {
                while let Some(joined) = set.join_next().await {
                    if let Ok(Some(ms)) = joined {
                        return Some(ms);
                    }
                }
                None
            })
            .await
            .ok()
            .flatten();

            set.abort_all();
            while set.join_next().await.is_some() {}
            winner
        })
    }

    fn probe_system_dns(
        &self,
        hostname: &str,
        timeout: Duration,
    ) -> BoxFuture<'_, Option<f64>> {
        let host = hostname.to_owned();
        Box::pin(async move {
            let start = Instant::now();
            match tokio::time::timeout(timeout, tokio::net::lookup_host((host.as_str(), 443))).await
            {
                Ok(Ok(mut addrs)) => addrs.next().map(|_| duration_ms(start.elapsed())),
                _ => None,
            }
        })
    }

    fn probe_direct_dns(
        &self,
        server: SocketAddr,
        hostname: &str,
        timeout: Duration,
    ) -> BoxFuture<'_, Option<f64>> {
        let host = hostname.to_owned();
        let txid = self.alloc_txid();
        Box::pin(async move {
            let query = build_dns_query(txid, &host)?;
            let bind_addr = if server.is_ipv6() {
                SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 0)
            } else {
                SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0)
            };

            let start = Instant::now();
            let udp_status = tokio::time::timeout(timeout, async {
                let socket = UdpSocket::bind(bind_addr).await.ok()?;
                socket.send_to(&query, server).await.ok()?;
                let mut buf = vec![0u8; MAX_UDP_DNS_RESPONSE];
                loop {
                    let (len, from) = socket.recv_from(&mut buf).await.ok()?;
                    if from != server {
                        continue;
                    }
                    if let Some(status) = parse_dns_response(&buf[..len], txid) {
                        return Some(status);
                    }
                }
            })
            .await
            .ok()
            .flatten();

            match udp_status {
                Some(DnsResponseStatus::Ok) => Some(duration_ms(start.elapsed())),
                Some(DnsResponseStatus::Truncated) => {
                    let remaining = timeout.saturating_sub(start.elapsed());
                    if remaining.is_zero() {
                        return None;
                    }
                    let tcp_ok = tokio::time::timeout(remaining, async {
                        let mut stream = TcpStream::connect(server).await.ok()?;
                        let len_prefix = u16::try_from(query.len()).ok()?.to_be_bytes();
                        stream.write_all(&len_prefix).await.ok()?;
                        stream.write_all(&query).await.ok()?;
                        let mut resp_len_buf = [0u8; 2];
                        stream.read_exact(&mut resp_len_buf).await.ok()?;
                        let resp_len = usize::from(u16::from_be_bytes(resp_len_buf));
                        if !(DNS_HEADER_LEN..=MAX_UDP_DNS_RESPONSE).contains(&resp_len) {
                            return None;
                        }
                        let mut resp = vec![0u8; resp_len];
                        stream.read_exact(&mut resp).await.ok()?;
                        match parse_dns_response(&resp, txid) {
                            Some(DnsResponseStatus::Ok) => Some(()),
                            _ => None,
                        }
                    })
                    .await
                    .ok()
                    .flatten();
                    tcp_ok.map(|()| duration_ms(start.elapsed()))
                }
                _ => None,
            }
        })
    }
}

/// Encodes an RFC 1035 recursive DNS A-record query for `hostname`.
pub fn build_dns_query(txid: u16, hostname: &str) -> Option<Vec<u8>> {
    let trimmed = hostname.trim_end_matches('.');
    if trimmed.is_empty() || trimmed.len() > 253 {
        return None;
    }

    let mut packet = Vec::with_capacity(DNS_HEADER_LEN + trimmed.len() + 6);
    packet.extend_from_slice(&txid.to_be_bytes());
    packet.extend_from_slice(&DNS_FLAG_RD.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());

    for label in trimmed.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return None;
        }
        packet.push(bytes.len() as u8);
        packet.extend_from_slice(bytes);
    }
    packet.push(0);
    packet.extend_from_slice(&DNS_TYPE_A.to_be_bytes());
    packet.extend_from_slice(&DNS_CLASS_IN.to_be_bytes());
    Some(packet)
}

/// Validates an RFC 1035 DNS response header against `expected_txid`.
pub fn parse_dns_response(packet: &[u8], expected_txid: u16) -> Option<DnsResponseStatus> {
    if packet.len() < DNS_HEADER_LEN {
        return None;
    }
    let txid = u16::from_be_bytes([packet[0], packet[1]]);
    if txid != expected_txid {
        return None;
    }
    let flags = u16::from_be_bytes([packet[2], packet[3]]);
    if (flags & DNS_FLAG_QR) == 0 {
        return None;
    }
    if (flags & DNS_FLAG_TC) != 0 {
        return Some(DnsResponseStatus::Truncated);
    }
    let rcode = flags & DNS_RCODE_MASK;
    if rcode == 0 {
        Some(DnsResponseStatus::Ok)
    } else {
        Some(DnsResponseStatus::ErrorCode(rcode))
    }
}

/// Stateful 5-layer probe coordinator with automatic ISP Hop-2 caching and rolling jitter.
pub struct ProbeEngine<P: PlatformNetwork, T: ProbeTransport> {
    platform: P,
    transport: T,
    config: ProbeConfig,
    cached_gateway: Option<IpAddr>,
    cached_isp_hop: Option<IpAddr>,
    last_hop_discovery_ms: Option<i64>,
    recent_anycast_rtts: VecDeque<f64>,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
}

impl ProbeEngine<Box<dyn PlatformNetwork>, TokioProbeTransport> {
    /// Creates an engine wired to the native OS unprivileged inspector and Tokio sockets.
    pub fn new_native(config: ProbeConfig) -> Self {
        Self::new(native_platform(), TokioProbeTransport::new(), config)
    }
}

impl<P: PlatformNetwork, T: ProbeTransport> ProbeEngine<P, T> {
    /// Creates an engine with explicit platform and transport implementations.
    pub fn new(platform: P, transport: T, config: ProbeConfig) -> Self {
        Self {
            platform,
            transport,
            config,
            cached_gateway: None,
            cached_isp_hop: None,
            last_hop_discovery_ms: None,
            recent_anycast_rtts: VecDeque::new(),
            clock: Box::new(now_utc_ms),
        }
    }

    /// Replaces the wall-clock callback for deterministic unit testing.
    pub fn with_clock<F>(mut self, clock: F) -> Self
    where
        F: Fn() -> i64 + Send + Sync + 'static,
    {
        self.clock = Box::new(clock);
        self
    }

    /// Returns the currently cached ISP Hop-2 address, if discovered.
    pub fn cached_isp_hop(&self) -> Option<IpAddr> {
        self.cached_isp_hop
    }

    /// Executes one concurrent 5-layer probe tick and evaluates the blame verdict.
    pub async fn tick(&mut self) -> ProbeTickResult {
        let ts_ms = (self.clock)();
        let topology = self
            .platform
            .discover_topology()
            .await
            .unwrap_or(NetworkTopology {
                interface_name: None,
                link_type: crate::model::LinkType::Unknown,
                link_up: false,
                gateway_ip: None,
                dns_servers: Vec::new(),
            });

        if !topology.link_up || topology.gateway_ip.is_none() {
            self.cached_gateway = None;
            self.cached_isp_hop = None;
            self.last_hop_discovery_ms = None;
            let snapshot = self.build_offline_snapshot(ts_ms, &topology);
            let verdict = evaluate_with_thresholds(&snapshot, &self.config.thresholds);
            return ProbeTickResult {
                topology,
                snapshot,
                verdict,
            };
        }

        let gateway_ip = topology.gateway_ip.expect("checked Some above");
        let isp_hop_ip = self.resolve_isp_hop(gateway_ip, ts_ms).await;

        let gw_fut =
            self.transport
                .probe_hop_tcp(gateway_ip, &self.config.hop_ports, self.config.probe_timeout);
        let isp_fut = async {
            match isp_hop_ip {
                Some(hop) => {
                    self.transport
                        .probe_hop_tcp(hop, &self.config.hop_ports, self.config.probe_timeout)
                        .await
                }
                None => None,
            }
        };
        let anycast_fut = self.probe_all_anycast();
        let sys_dns_fut = self
            .transport
            .probe_system_dns(&self.config.dns_probe_host, self.config.probe_timeout);
        let direct_dns_fut = self.transport.probe_direct_dns(
            self.config.direct_dns_server,
            &self.config.dns_probe_host,
            self.config.probe_timeout,
        );

        let (gw_rtt, isp_rtt, anycast_results, sys_dns_rtt, direct_dns_rtt) =
            tokio::join!(gw_fut, isp_fut, anycast_fut, sys_dns_fut, direct_dns_fut);

        let gateway_ms = sanitize_ms(gw_rtt);
        let isp_hop_ms = sanitize_ms(isp_rtt);
        let sys_dns_ms = sanitize_ms(sys_dns_rtt);
        let direct_dns_ms = sanitize_ms(direct_dns_rtt);

        let (anycast_ms, anycast_loss_pct) = summarize_anycast(&anycast_results);
        let anycast_jitter_ms = self.update_rolling_jitter(anycast_ms);

        let snapshot = ProbeSnapshot {
            ts_ms,
            link_type: topology.link_type,
            link_up: topology.link_up,
            gateway_ip: Some(gateway_ip.to_string()),
            gateway_ms,
            gateway_lost: gateway_ms.is_none(),
            isp_hop_ip: isp_hop_ip.map(|ip| ip.to_string()),
            isp_hop_ms,
            isp_hop_lost: isp_hop_ip.is_some() && isp_hop_ms.is_none(),
            anycast_results,
            anycast_ms,
            anycast_jitter_ms,
            anycast_loss_pct,
            sys_dns_ms,
            sys_dns_failed: sys_dns_ms.is_none(),
            direct_dns_ms,
            direct_dns_failed: direct_dns_ms.is_none(),
        };

        let verdict = evaluate_with_thresholds(&snapshot, &self.config.thresholds);
        ProbeTickResult {
            topology,
            snapshot,
            verdict,
        }
    }

    /// Runs a probe tick, evaluates the blame verdict, and persists it into `store`.
    pub async fn tick_and_record(
        &mut self,
        store: &mut Store,
    ) -> Result<(ProbeTickResult, ProbeSample), StoreError> {
        let tick = self.tick().await;
        let sample = NewProbeSample::from_snapshot(&tick.snapshot, &tick.verdict);
        let persisted = store.record_probe(&sample, &tick.verdict)?;
        Ok((tick, persisted))
    }

    async fn resolve_isp_hop(&mut self, gateway_ip: IpAddr, now_ms: i64) -> Option<IpAddr> {
        let refresh_ms = i64::try_from(self.config.isp_hop_refresh_interval.as_millis())
            .unwrap_or(i64::MAX);
        let retry_ms = if self.cached_isp_hop.is_none() {
            refresh_ms.min(ISP_HOP_RETRY_INTERVAL_MS)
        } else {
            refresh_ms
        };
        let gateway_changed = self.cached_gateway != Some(gateway_ip);
        let stale = self
            .last_hop_discovery_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= retry_ms);

        if gateway_changed {
            self.cached_gateway = Some(gateway_ip);
            self.cached_isp_hop = None;
        }

        if gateway_changed || stale {
            let probe_target = self
                .config
                .anycast_targets
                .iter()
                .map(SocketAddr::ip)
                .find(|ip| ip.is_ipv4() == gateway_ip.is_ipv4())
                .unwrap_or(self.config.direct_dns_server.ip());
            let discovered = self
                .platform
                .discover_isp_hop(gateway_ip, probe_target, self.config.hop_discovery_timeout)
                .await
                .ok()
                .flatten();
            self.cached_isp_hop = discovered;
            self.last_hop_discovery_ms = Some(now_ms);
        }

        self.cached_isp_hop
    }

    async fn probe_all_anycast(&self) -> Vec<AnycastTargetResult> {
        let futures: Vec<_> = self
            .config
            .anycast_targets
            .iter()
            .map(|&addr| async move {
                let raw = self
                    .transport
                    .probe_tcp_connect(addr, self.config.probe_timeout)
                    .await;
                let rtt_ms = sanitize_ms(raw);
                AnycastTargetResult {
                    target: addr.to_string(),
                    rtt_ms,
                    reachable: rtt_ms.is_some(),
                }
            })
            .collect();
        join_all_vec(futures).await
    }

    fn build_offline_snapshot(&mut self, ts_ms: i64, topology: &NetworkTopology) -> ProbeSnapshot {
        let anycast_results: Vec<AnycastTargetResult> = self
            .config
            .anycast_targets
            .iter()
            .map(|addr| AnycastTargetResult {
                target: addr.to_string(),
                rtt_ms: None,
                reachable: false,
            })
            .collect();
        let anycast_loss_pct = 100.0;
        ProbeSnapshot {
            ts_ms,
            link_type: topology.link_type,
            link_up: topology.link_up,
            gateway_ip: topology.gateway_ip.map(|ip| ip.to_string()),
            gateway_ms: None,
            gateway_lost: topology.gateway_ip.is_some(),
            isp_hop_ip: None,
            isp_hop_ms: None,
            isp_hop_lost: false,
            anycast_results,
            anycast_ms: None,
            anycast_jitter_ms: None,
            anycast_loss_pct,
            sys_dns_ms: None,
            sys_dns_failed: true,
            direct_dns_ms: None,
            direct_dns_failed: true,
        }
    }

    fn update_rolling_jitter(&mut self, anycast_ms: Option<f64>) -> Option<f64> {
        let rtt = sanitize_ms(anycast_ms)?;
        let cap = self.config.jitter_window.max(1);
        while self.recent_anycast_rtts.len() >= cap {
            self.recent_anycast_rtts.pop_front();
        }
        self.recent_anycast_rtts.push_back(rtt);
        if self.recent_anycast_rtts.len() < 2 {
            return Some(0.0);
        }
        let mut delta_sum = 0.0;
        let mut pairs = 0usize;
        let mut iter = self.recent_anycast_rtts.iter().copied();
        if let Some(mut prev) = iter.next() {
            for curr in iter {
                delta_sum += (curr - prev).abs();
                prev = curr;
                pairs += 1;
            }
        }
        if pairs > 0 {
            Some(delta_sum / pairs as f64)
        } else {
            Some(0.0)
        }
    }
}

async fn join_all_vec<F, T>(futures: Vec<F>) -> Vec<T>
where
    F: std::future::Future<Output = T>,
{
    let mut results = Vec::with_capacity(futures.len());
    let mut pinned: Vec<std::pin::Pin<Box<F>>> = futures.into_iter().map(Box::pin).collect();
    let mut slots: Vec<Option<T>> = std::iter::repeat_with(|| None).take(pinned.len()).collect();
    std::future::poll_fn(|cx| {
        let mut pending = false;
        for (idx, fut) in pinned.iter_mut().enumerate() {
            if slots[idx].is_some() {
                continue;
            }
            match fut.as_mut().poll(cx) {
                std::task::Poll::Ready(val) => slots[idx] = Some(val),
                std::task::Poll::Pending => pending = true,
            }
        }
        if pending {
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(())
        }
    })
    .await;
    for val in slots.into_iter().flatten() {
        results.push(val);
    }
    results
}

fn summarize_anycast(results: &[AnycastTargetResult]) -> (Option<f64>, f64) {
    if results.is_empty() {
        return (None, 100.0);
    }
    let mut sum = 0.0;
    let mut reachable = 0usize;
    for r in results {
        if r.reachable {
            if let Some(rtt) = sanitize_ms(r.rtt_ms) {
                sum += rtt;
                reachable += 1;
            }
        }
    }
    let loss_pct = ((results.len() - reachable) as f64 / results.len() as f64) * 100.0;
    let avg_ms = if reachable > 0 {
        Some(sum / reachable as f64)
    } else {
        None
    };
    (avg_ms, loss_pct)
}

fn duration_ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicI64, AtomicUsize};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::model::{FaultDomain, LinkType};
    use crate::platform::PlatformError;

    struct MockPlatform {
        topology: Arc<Mutex<NetworkTopology>>,
        hops: Arc<Mutex<HashMap<IpAddr, Option<IpAddr>>>>,
        hop_calls: Arc<AtomicUsize>,
    }

    impl PlatformNetwork for MockPlatform {
        fn discover_topology(&self) -> BoxFuture<'_, Result<NetworkTopology, PlatformError>> {
            let topo = self.topology.lock().unwrap().clone();
            Box::pin(async move { Ok(topo) })
        }

        fn discover_isp_hop(
            &self,
            gateway_ip: IpAddr,
            _target: IpAddr,
            _timeout: Duration,
        ) -> BoxFuture<'_, Result<Option<IpAddr>, PlatformError>> {
            self.hop_calls.fetch_add(1, Ordering::SeqCst);
            let hop = self.hops.lock().unwrap().get(&gateway_ip).copied().flatten();
            Box::pin(async move { Ok(hop) })
        }
    }

    struct MockTransport {
        delay: Duration,
        tcp_rtts: Arc<Mutex<HashMap<SocketAddr, Option<f64>>>>,
        hop_rtts: Arc<Mutex<HashMap<IpAddr, Option<f64>>>>,
        sys_dns_ms: Arc<Mutex<Option<f64>>>,
        direct_dns_ms: Arc<Mutex<Option<f64>>>,
    }

    impl ProbeTransport for MockTransport {
        fn probe_tcp_connect(
            &self,
            addr: SocketAddr,
            _timeout: Duration,
        ) -> BoxFuture<'_, Option<f64>> {
            let delay = self.delay;
            let rtt = self.tcp_rtts.lock().unwrap().get(&addr).copied().flatten();
            Box::pin(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                rtt
            })
        }

        fn probe_hop_tcp(
            &self,
            ip: IpAddr,
            _ports: &[u16],
            _timeout: Duration,
        ) -> BoxFuture<'_, Option<f64>> {
            let delay = self.delay;
            let rtt = self.hop_rtts.lock().unwrap().get(&ip).copied().flatten();
            Box::pin(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                rtt
            })
        }

        fn probe_system_dns(
            &self,
            _hostname: &str,
            _timeout: Duration,
        ) -> BoxFuture<'_, Option<f64>> {
            let delay = self.delay;
            let rtt = *self.sys_dns_ms.lock().unwrap();
            Box::pin(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                rtt
            })
        }

        fn probe_direct_dns(
            &self,
            _server: SocketAddr,
            _hostname: &str,
            _timeout: Duration,
        ) -> BoxFuture<'_, Option<f64>> {
            let delay = self.delay;
            let rtt = *self.direct_dns_ms.lock().unwrap();
            Box::pin(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                rtt
            })
        }
    }

    struct ProbeFixtures {
        topo: Arc<Mutex<NetworkTopology>>,
        hops: Arc<Mutex<HashMap<IpAddr, Option<IpAddr>>>>,
        hop_calls: Arc<AtomicUsize>,
        tcp_rtts: Arc<Mutex<HashMap<SocketAddr, Option<f64>>>>,
        hop_rtts: Arc<Mutex<HashMap<IpAddr, Option<f64>>>>,
        sys_dns: Arc<Mutex<Option<f64>>>,
        direct_dns: Arc<Mutex<Option<f64>>>,
    }

    fn base_fixtures() -> ProbeFixtures {
        let gw: IpAddr = "192.168.1.1".parse().unwrap();
        let isp: IpAddr = "10.10.0.1".parse().unwrap();
        let topo = Arc::new(Mutex::new(NetworkTopology {
            interface_name: Some("wlan0".to_owned()),
            link_type: LinkType::Wifi,
            link_up: true,
            gateway_ip: Some(gw),
            dns_servers: vec![gw],
        }));
        let mut hops_map = HashMap::new();
        hops_map.insert(gw, Some(isp));
        let hops = Arc::new(Mutex::new(hops_map));
        let hop_calls = Arc::new(AtomicUsize::new(0));

        let mut tcp_map = HashMap::new();
        tcp_map.insert("1.1.1.1:443".parse().unwrap(), Some(18.0));
        tcp_map.insert("8.8.8.8:443".parse().unwrap(), Some(20.0));
        tcp_map.insert("9.9.9.9:443".parse().unwrap(), Some(22.0));
        let tcp_rtts = Arc::new(Mutex::new(tcp_map));

        let mut hop_map = HashMap::new();
        hop_map.insert(gw, Some(1.5));
        hop_map.insert(isp, Some(9.0));
        let hop_rtts = Arc::new(Mutex::new(hop_map));

        let sys_dns = Arc::new(Mutex::new(Some(22.0)));
        let direct_dns = Arc::new(Mutex::new(Some(16.0)));
        ProbeFixtures {
            topo,
            hops,
            hop_calls,
            tcp_rtts,
            hop_rtts,
            sys_dns,
            direct_dns,
        }
    }

    #[test]
    fn builds_and_validates_rfc1035_dns_messages() {
        let query = build_dns_query(0x1234, "example.com").unwrap();
        assert_eq!(&query[0..2], &[0x12, 0x34]);
        assert_eq!(&query[12..20], &[7, b'e', b'x', b'a', b'm', b'p', b'l', b'e']);
        assert_eq!(query[query.len() - 5], 0);
        assert!(build_dns_query(1, "").is_none());
        assert!(build_dns_query(1, "bad..host").is_none());
        assert!(build_dns_query(1, &"a".repeat(64)).is_none());

        let mut ok_resp = [0u8; 12];
        ok_resp[0..2].copy_from_slice(&0x1234u16.to_be_bytes());
        ok_resp[2..4].copy_from_slice(&0x8180u16.to_be_bytes());
        assert_eq!(parse_dns_response(&ok_resp, 0x1234), Some(DnsResponseStatus::Ok));
        assert_eq!(parse_dns_response(&ok_resp, 0x9999), None);

        let mut tc_resp = ok_resp;
        tc_resp[2..4].copy_from_slice(&(DNS_FLAG_QR | DNS_FLAG_TC).to_be_bytes());
        assert_eq!(
            parse_dns_response(&tc_resp, 0x1234),
            Some(DnsResponseStatus::Truncated)
        );

        let mut nx_resp = ok_resp;
        nx_resp[2..4].copy_from_slice(&(DNS_FLAG_QR | 3).to_be_bytes());
        assert_eq!(
            parse_dns_response(&nx_resp, 0x1234),
            Some(DnsResponseStatus::ErrorCode(3))
        );
        assert_eq!(parse_dns_response(&[0u8; 4], 0x1234), None);
    }

    #[tokio::test]
    async fn executes_all_five_layers_concurrently() {
        let f = base_fixtures();
        let mut engine = ProbeEngine::new(
            MockPlatform {
                topology: f.topo,
                hops: f.hops,
                hop_calls: f.hop_calls,
            },
            MockTransport {
                delay: Duration::from_millis(60),
                tcp_rtts: f.tcp_rtts,
                hop_rtts: f.hop_rtts,
                sys_dns_ms: f.sys_dns,
                direct_dns_ms: f.direct_dns,
            },
            ProbeConfig::default(),
        );

        let start = Instant::now();
        let tick = engine.tick().await;
        let elapsed = start.elapsed();

        assert!(
            elapsed < Duration::from_millis(220),
            "expected concurrent probe execution, took {elapsed:?}"
        );
        assert_eq!(tick.verdict.fault_domain, FaultDomain::Healthy);
        assert_eq!(tick.snapshot.gateway_ms, Some(1.5));
        assert_eq!(tick.snapshot.isp_hop_ms, Some(9.0));
        assert_eq!(tick.snapshot.anycast_ms, Some(20.0));
        assert_eq!(tick.snapshot.anycast_jitter_ms, Some(0.0));
        assert_eq!(tick.snapshot.anycast_loss_pct, 0.0);
        assert_eq!(tick.snapshot.sys_dns_ms, Some(22.0));
        assert_eq!(tick.snapshot.direct_dns_ms, Some(16.0));
    }

    #[tokio::test]
    async fn rediscovers_isp_hop_on_gateway_change_and_clears_when_offline() {
        let f = base_fixtures();
        let gw2: IpAddr = "10.0.0.1".parse().unwrap();
        let isp2: IpAddr = "10.200.0.1".parse().unwrap();
        f.hops.lock().unwrap().insert(gw2, Some(isp2));
        f.hop_rtts.lock().unwrap().insert(gw2, Some(1.2));
        f.hop_rtts.lock().unwrap().insert(isp2, Some(14.0));

        let clock_ms = Arc::new(AtomicI64::new(1_700_000_000_000));
        let clock_ref = Arc::clone(&clock_ms);
        let mut engine = ProbeEngine::new(
            MockPlatform {
                topology: Arc::clone(&f.topo),
                hops: f.hops,
                hop_calls: Arc::clone(&f.hop_calls),
            },
            MockTransport {
                delay: Duration::ZERO,
                tcp_rtts: f.tcp_rtts,
                hop_rtts: f.hop_rtts,
                sys_dns_ms: f.sys_dns,
                direct_dns_ms: f.direct_dns,
            },
            ProbeConfig::default(),
        )
        .with_clock(move || clock_ref.load(Ordering::SeqCst));

        let t1 = engine.tick().await;
        assert_eq!(t1.snapshot.isp_hop_ip.as_deref(), Some("10.10.0.1"));
        assert_eq!(f.hop_calls.load(Ordering::SeqCst), 1);

        clock_ms.fetch_add(10_000, Ordering::SeqCst);
        let t2 = engine.tick().await;
        assert_eq!(t2.snapshot.isp_hop_ip.as_deref(), Some("10.10.0.1"));
        assert_eq!(f.hop_calls.load(Ordering::SeqCst), 1);

        f.topo.lock().unwrap().gateway_ip = Some(gw2);
        let t3 = engine.tick().await;
        assert_eq!(t3.snapshot.isp_hop_ip.as_deref(), Some("10.200.0.1"));
        assert_eq!(f.hop_calls.load(Ordering::SeqCst), 2);

        f.topo.lock().unwrap().link_up = false;
        let t4 = engine.tick().await;
        assert_eq!(t4.verdict.fault_domain, FaultDomain::LocalLink);
        assert_eq!(engine.cached_isp_hop(), None);
    }

    #[tokio::test]
    async fn retries_failed_isp_hop_discovery_after_short_backoff() {
        let f = base_fixtures();
        let gw: IpAddr = "192.168.1.1".parse().unwrap();
        let isp: IpAddr = "10.10.0.1".parse().unwrap();
        f.hops.lock().unwrap().insert(gw, None);

        let clock_ms = Arc::new(AtomicI64::new(1_700_000_000_000));
        let clock_ref = Arc::clone(&clock_ms);
        let mut engine = ProbeEngine::new(
            MockPlatform {
                topology: f.topo,
                hops: Arc::clone(&f.hops),
                hop_calls: Arc::clone(&f.hop_calls),
            },
            MockTransport {
                delay: Duration::ZERO,
                tcp_rtts: f.tcp_rtts,
                hop_rtts: f.hop_rtts,
                sys_dns_ms: f.sys_dns,
                direct_dns_ms: f.direct_dns,
            },
            ProbeConfig::default(),
        )
        .with_clock(move || clock_ref.load(Ordering::SeqCst));

        assert_eq!(engine.tick().await.snapshot.isp_hop_ip, None);
        assert_eq!(f.hop_calls.load(Ordering::SeqCst), 1);

        clock_ms.fetch_add(15_000, Ordering::SeqCst);
        assert_eq!(engine.tick().await.snapshot.isp_hop_ip, None);
        assert_eq!(f.hop_calls.load(Ordering::SeqCst), 1);

        f.hops.lock().unwrap().insert(gw, Some(isp));
        clock_ms.fetch_add(16_000, Ordering::SeqCst);
        assert_eq!(
            engine.tick().await.snapshot.isp_hop_ip.as_deref(),
            Some("10.10.0.1")
        );
        assert_eq!(f.hop_calls.load(Ordering::SeqCst), 2);

        clock_ms.fetch_add(60_000, Ordering::SeqCst);
        assert_eq!(
            engine.tick().await.snapshot.isp_hop_ip.as_deref(),
            Some("10.10.0.1")
        );
        assert_eq!(f.hop_calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn tracks_rolling_jitter_and_handles_lost_and_non_finite_samples() {
        let f = base_fixtures();
        let mut engine = ProbeEngine::new(
            MockPlatform {
                topology: f.topo,
                hops: f.hops,
                hop_calls: f.hop_calls,
            },
            MockTransport {
                delay: Duration::ZERO,
                tcp_rtts: Arc::clone(&f.tcp_rtts),
                hop_rtts: f.hop_rtts,
                sys_dns_ms: f.sys_dns,
                direct_dns_ms: f.direct_dns,
            },
            ProbeConfig {
                jitter_window: 3,
                ..ProbeConfig::default()
            },
        );

        let set_all = |rtts: &Arc<Mutex<HashMap<SocketAddr, Option<f64>>>>, val: Option<f64>| {
            let mut m = rtts.lock().unwrap();
            for v in m.values_mut() {
                *v = val;
            }
        };

        set_all(&f.tcp_rtts, Some(20.0));
        assert_eq!(engine.tick().await.snapshot.anycast_jitter_ms, Some(0.0));

        set_all(&f.tcp_rtts, Some(30.0));
        assert_eq!(engine.tick().await.snapshot.anycast_jitter_ms, Some(10.0));

        set_all(&f.tcp_rtts, Some(10.0));
        assert_eq!(engine.tick().await.snapshot.anycast_jitter_ms, Some(15.0));

        set_all(&f.tcp_rtts, Some(f64::NAN));
        let lost = engine.tick().await;
        assert_eq!(lost.snapshot.anycast_ms, None);
        assert_eq!(lost.snapshot.anycast_jitter_ms, None);
        assert_eq!(lost.snapshot.anycast_loss_pct, 100.0);
    }

    #[tokio::test]
    async fn tick_and_record_coalesces_incidents_and_preserves_ledger() {
        let f = base_fixtures();
        let isp: IpAddr = "10.10.0.1".parse().unwrap();
        let clock_ms = Arc::new(AtomicI64::new(1_700_000_000_000));
        let clock_ref = Arc::clone(&clock_ms);

        let mut engine = ProbeEngine::new(
            MockPlatform {
                topology: f.topo,
                hops: f.hops,
                hop_calls: f.hop_calls,
            },
            MockTransport {
                delay: Duration::ZERO,
                tcp_rtts: f.tcp_rtts,
                hop_rtts: Arc::clone(&f.hop_rtts),
                sys_dns_ms: f.sys_dns,
                direct_dns_ms: f.direct_dns,
            },
            ProbeConfig::default(),
        )
        .with_clock(move || clock_ref.load(Ordering::SeqCst));

        let mut store = Store::open_in_memory().unwrap();

        f.hop_rtts.lock().unwrap().insert(isp, None);
        let (t1, s1) = engine.tick_and_record(&mut store).await.unwrap();
        assert_eq!(t1.verdict.fault_domain, FaultDomain::IspAccess);
        assert_eq!(s1.fault_domain, FaultDomain::IspAccess);
        assert!(store.open_incident().unwrap().is_some());

        clock_ms.fetch_add(15_000, Ordering::SeqCst);
        let (_, _) = engine.tick_and_record(&mut store).await.unwrap();

        f.hop_rtts.lock().unwrap().insert(isp, Some(10.0));
        clock_ms.fetch_add(5_000, Ordering::SeqCst);
        let (t3, _) = engine.tick_and_record(&mut store).await.unwrap();
        assert_eq!(t3.verdict.fault_domain, FaultDomain::Healthy);

        clock_ms.fetch_add(35_000, Ordering::SeqCst);
        let (_, _) = engine.tick_and_record(&mut store).await.unwrap();

        assert!(store.open_incident().unwrap().is_none());
        let incidents = store
            .incidents_in_window(1_699_999_000_000, 1_700_010_000_000)
            .unwrap();
        assert_eq!(incidents.len(), 1);
        assert_eq!(incidents[0].fault_domain, FaultDomain::IspAccess);
        assert!(incidents[0].router_healthy);
        assert!(store.verify_ledger().unwrap().valid);
    }

    #[tokio::test]
    #[ignore = "requires live host network"]
    async fn live_linux_unprivileged_probe_smoke() {
        let mut engine = ProbeEngine::new_native(ProbeConfig::default());
        let tick = engine.tick().await;
        println!(
            "live smoke: iface={:?} link={:?} up={} gw={:?} ({:?}ms) isp={:?} ({:?}ms) anycast={:?}ms loss={:.1}% sys_dns={:?}ms direct_dns={:?}ms domain={:?}",
            tick.topology.interface_name,
            tick.topology.link_type,
            tick.topology.link_up,
            tick.snapshot.gateway_ip,
            tick.snapshot.gateway_ms,
            tick.snapshot.isp_hop_ip,
            tick.snapshot.isp_hop_ms,
            tick.snapshot.anycast_ms,
            tick.snapshot.anycast_loss_pct,
            tick.snapshot.sys_dns_ms,
            tick.snapshot.direct_dns_ms,
            tick.verdict.fault_domain,
        );
        assert!(tick.topology.link_up);
        assert!(tick.snapshot.gateway_ip.is_some());
        assert!(tick.snapshot.gateway_ms.is_some());
        let reachable_anycast = tick
            .snapshot
            .anycast_results
            .iter()
            .filter(|r| r.reachable)
            .count();
        assert!(
            reachable_anycast >= 2,
            "expected >= 2 reachable anycast targets, got {reachable_anycast}: {:?}",
            tick.snapshot.anycast_results
        );
        assert!(tick.snapshot.sys_dns_ms.is_some());
        assert!(tick.snapshot.direct_dns_ms.is_some());
    }
}
