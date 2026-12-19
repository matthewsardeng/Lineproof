//! Cross-platform unprivileged network topology and first-hop ISP discovery.

pub mod linux;
pub mod macos;
pub mod windows;

use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::pin::Pin;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use crate::model::LinkType;

const MAX_STDOUT_BYTES: usize = 256 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;

/// Heap-allocated `Send` future enabling object-safe async traits without `async-trait`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Snapshot of host routing, interface medium, and configured DNS resolvers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkTopology {
    pub interface_name: Option<String>,
    pub link_type: LinkType,
    pub link_up: bool,
    pub gateway_ip: Option<IpAddr>,
    pub dns_servers: Vec<IpAddr>,
}

/// Errors produced by unprivileged topology or ISP hop discovery.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("command timed out: {0}")]
    Timeout(String),
    #[error("command failed ({program}): {detail}")]
    CommandFailed { program: String, detail: String },
    #[error("parse error: {0}")]
    Parse(String),
}

/// Unprivileged OS network inspection interface injectable for deterministic testing.
pub trait PlatformNetwork: Send + Sync {
    /// Discovers the active default route, link medium/state, and system DNS resolvers.
    fn discover_topology(&self) -> BoxFuture<'_, Result<NetworkTopology, PlatformError>>;

    /// Discovers the first reachable hop beyond `gateway_ip` on the path to `target`.
    fn discover_isp_hop(
        &self,
        gateway_ip: IpAddr,
        target: IpAddr,
        timeout: Duration,
    ) -> BoxFuture<'_, Result<Option<IpAddr>, PlatformError>>;
}

impl PlatformNetwork for Box<dyn PlatformNetwork> {
    fn discover_topology(&self) -> BoxFuture<'_, Result<NetworkTopology, PlatformError>> {
        (**self).discover_topology()
    }

    fn discover_isp_hop(
        &self,
        gateway_ip: IpAddr,
        target: IpAddr,
        timeout: Duration,
    ) -> BoxFuture<'_, Result<Option<IpAddr>, PlatformError>> {
        (**self).discover_isp_hop(gateway_ip, target, timeout)
    }
}

/// Captured subprocess output bounded in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommandOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

async fn read_bounded<R: AsyncRead + Unpin>(
    reader: Option<R>,
    limit: usize,
) -> std::io::Result<Vec<u8>> {
    let Some(reader) = reader else {
        return Ok(Vec::new());
    };
    let mut buf = Vec::new();
    reader.take(limit as u64).read_to_end(&mut buf).await?;
    Ok(buf)
}

/// Runs a subprocess with bounded output capture, explicit timeout kill/reap, and no stdin.
pub(crate) async fn run_command_with_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandOutput, PlatformError> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW prevents console flashes when invoked from the desktop app.
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let run = async {
        let (out_res, err_res, status_res) = tokio::join!(
            read_bounded(stdout, MAX_STDOUT_BYTES),
            read_bounded(stderr, MAX_STDERR_BYTES),
            child.wait()
        );
        Ok::<_, std::io::Error>((out_res?, err_res?, status_res?))
    };

    match tokio::time::timeout(timeout, run).await {
        Ok(Ok((out_bytes, err_bytes, status))) => Ok(CommandOutput {
            success: status.success(),
            stdout: String::from_utf8_lossy(&out_bytes).into_owned(),
            stderr: String::from_utf8_lossy(&err_bytes).into_owned(),
        }),
        Ok(Err(err)) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(PlatformError::Io(err))
        }
        Err(_) => {
            // Reap explicitly after kill so timed-out traceroute/tracert processes cannot linger.
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(PlatformError::Timeout(format!(
                "{program} {}",
                args.join(" ")
            )))
        }
    }
}

/// Parses an IP token after removing surrounding brackets/punctuation and `%zone` suffixes.
pub(crate) fn parse_ip_strip_zone(token: &str) -> Option<IpAddr> {
    let trimmed = token.trim_matches(|c: char| {
        matches!(
            c,
            '(' | ')' | '[' | ']' | ',' | ';' | ':' | '<' | '>' | '"' | '\''
        )
    });
    if trimmed.is_empty() {
        return None;
    }
    let without_zone = trimmed.split('%').next().unwrap_or(trimmed);
    without_zone.parse::<IpAddr>().ok()
}

/// Checks whether a discovered hop is suitable as the ISP first hop beyond `gateway_ip`.
pub(crate) fn is_usable_hop_ip(ip: IpAddr, gateway_ip: IpAddr) -> bool {
    if ip == gateway_ip || ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return false;
    }
    match ip {
        IpAddr::V4(v4) => !is_ipv4_link_local(v4),
        IpAddr::V6(v6) => !is_ipv6_link_local(v6),
    }
}

fn is_ipv4_link_local(ip: Ipv4Addr) -> bool {
    ip.octets()[0] == 169 && ip.octets()[1] == 254
}

fn is_ipv6_link_local(ip: Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xffc0) == 0xfe80
}

pub(crate) fn push_unique_ip(out: &mut Vec<IpAddr>, ip: IpAddr) {
    if !ip.is_unspecified() && !out.contains(&ip) {
        out.push(ip);
    }
}

/// Returns the native unprivileged network inspector for the current operating system.
pub fn native_platform() -> Box<dyn PlatformNetwork> {
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::LinuxNetwork)
    }
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacosNetwork)
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsNetwork)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Box::new(UnsupportedPlatform)
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
struct UnsupportedPlatform;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
impl PlatformNetwork for UnsupportedPlatform {
    fn discover_topology(&self) -> BoxFuture<'_, Result<NetworkTopology, PlatformError>> {
        Box::pin(async {
            Err(PlatformError::CommandFailed {
                program: "platform".to_owned(),
                detail: "unsupported operating system".to_owned(),
            })
        })
    }

    fn discover_isp_hop(
        &self,
        _gateway_ip: IpAddr,
        _target: IpAddr,
        _timeout: Duration,
    ) -> BoxFuture<'_, Result<Option<IpAddr>, PlatformError>> {
        Box::pin(async { Ok(None) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_zone_parses_ipv4_ipv6_and_rejects_garbage() {
        assert_eq!(
            parse_ip_strip_zone("(192.168.1.1)"),
            Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)))
        );
        assert_eq!(
            parse_ip_strip_zone("fe80::1%eth0,"),
            Some(IpAddr::V6("fe80::1".parse().unwrap()))
        );
        assert_eq!(
            parse_ip_strip_zone("[2001:db8::1]"),
            Some(IpAddr::V6("2001:db8::1".parse().unwrap()))
        );
        assert_eq!(parse_ip_strip_zone("link#5"), None);
        assert_eq!(parse_ip_strip_zone("*"), None);
    }

    #[test]
    fn usable_hop_filters_gateway_and_special_addresses() {
        let gw: IpAddr = "192.168.1.1".parse().unwrap();
        assert!(!is_usable_hop_ip(gw, gw));
        assert!(!is_usable_hop_ip("127.0.0.1".parse().unwrap(), gw));
        assert!(!is_usable_hop_ip("0.0.0.0".parse().unwrap(), gw));
        assert!(!is_usable_hop_ip("169.254.1.2".parse().unwrap(), gw));
        assert!(!is_usable_hop_ip("224.0.0.1".parse().unwrap(), gw));
        assert!(!is_usable_hop_ip("fe80::1".parse().unwrap(), gw));
        assert!(is_usable_hop_ip("192.168.100.1".parse().unwrap(), gw));
        assert!(is_usable_hop_ip("10.56.0.1".parse().unwrap(), gw));
        assert!(is_usable_hop_ip("100.64.0.1".parse().unwrap(), gw));
        assert!(is_usable_hop_ip("203.0.113.1".parse().unwrap(), gw));
        assert!(is_usable_hop_ip("2001:db8::2".parse().unwrap(), gw));
    }

    #[tokio::test]
    async fn command_timeout_reaps_subprocess_cleanly() {
        #[cfg(unix)]
        {
            let err = run_command_with_timeout("sleep", &["5"], Duration::from_millis(80))
                .await
                .unwrap_err();
            assert!(matches!(err, PlatformError::Timeout(_)));
        }
    }
}
