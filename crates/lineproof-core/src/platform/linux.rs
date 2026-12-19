//! Linux unprivileged network topology and ISP first-hop discovery.

use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::time::Duration;

use crate::model::LinkType;
use crate::platform::{
    is_usable_hop_ip, parse_ip_strip_zone, push_unique_ip, run_command_with_timeout, BoxFuture,
    NetworkTopology, PlatformError, PlatformNetwork,
};

const RTF_UP: u32 = 0x1;
const RTF_GATEWAY: u32 = 0x2;

/// Parsed default route selected from `/proc/net/route` or `ip route`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinuxDefaultRoute {
    pub interface: String,
    pub gateway: IpAddr,
    pub metric: u32,
}

/// Unprivileged Linux network inspector using procfs, sysfs, and traceroute/tracepath.
#[derive(Debug, Default, Clone)]
pub struct LinuxNetwork;

impl PlatformNetwork for LinuxNetwork {
    fn discover_topology(&self) -> BoxFuture<'_, Result<NetworkTopology, PlatformError>> {
        Box::pin(async {
            let route = match std::fs::read_to_string("/proc/net/route") {
                Ok(content) => parse_proc_net_route(&content),
                Err(_) => None,
            };

            let route = match route {
                Some(r) => Some(r),
                None => match run_command_with_timeout(
                    "ip",
                    &["-6", "route", "show", "default"],
                    Duration::from_secs(2),
                )
                .await
                {
                    Ok(out) if out.success => parse_ip_route_default(&out.stdout),
                    _ => None,
                },
            };

            let dns_servers = std::fs::read_to_string("/etc/resolv.conf")
                .map(|c| parse_resolv_conf(&c))
                .unwrap_or_default();

            if let Some(default_route) = route {
                let (link_type, link_up) = inspect_linux_interface(&default_route.interface);
                return Ok(NetworkTopology {
                    interface_name: Some(default_route.interface),
                    link_type,
                    link_up,
                    gateway_ip: Some(default_route.gateway),
                    dns_servers,
                });
            }

            let (interface_name, link_type, link_up) = detect_fallback_linux_link();
            Ok(NetworkTopology {
                interface_name,
                link_type,
                link_up,
                gateway_ip: None,
                dns_servers,
            })
        })
    }

    fn discover_isp_hop(
        &self,
        gateway_ip: IpAddr,
        target: IpAddr,
        timeout: Duration,
    ) -> BoxFuture<'_, Result<Option<IpAddr>, PlatformError>> {
        Box::pin(async move {
            let target_str = target.to_string();
            let tr_args: Vec<&str> = if target.is_ipv6() {
                vec!["-6", "-n", "-m", "3", "-w", "1", "-q", "1", &target_str]
            } else {
                vec!["-n", "-m", "3", "-w", "1", "-q", "1", &target_str]
            };

            match run_command_with_timeout("traceroute", &tr_args, timeout).await {
                Ok(out) => {
                    if let Some(hop) = parse_traceroute_isp_hop(&out.stdout, gateway_ip) {
                        return Ok(Some(hop));
                    }
                }
                Err(PlatformError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(PlatformError::Timeout(_)) => {}
                Err(_) => {}
            }

            let tp_args: Vec<&str> = if target.is_ipv6() {
                vec!["-6", "-n", "-m", "3", &target_str]
            } else {
                vec!["-n", "-m", "3", &target_str]
            };

            match run_command_with_timeout("tracepath", &tp_args, timeout).await {
                Ok(out) => Ok(parse_traceroute_isp_hop(&out.stdout, gateway_ip)),
                Err(PlatformError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                    Ok(None)
                }
                Err(PlatformError::Timeout(_)) => Ok(None),
                Err(_) => Ok(None),
            }
        })
    }
}

/// Parses `/proc/net/route` and returns the lowest-metric IPv4 default gateway route.
pub fn parse_proc_net_route(content: &str) -> Option<LinuxDefaultRoute> {
    let mut best: Option<LinuxDefaultRoute> = None;
    for line in content.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 8 {
            continue;
        }
        let iface = fields[0];
        let destination = fields[1];
        let gateway_hex = fields[2];
        let flags_hex = fields[3];
        let metric_str = fields[6];
        let mask = fields[7];

        if destination != "00000000" || mask != "00000000" {
            continue;
        }
        let Ok(flags) = u32::from_str_radix(flags_hex, 16) else {
            continue;
        };
        if (flags & (RTF_UP | RTF_GATEWAY)) != (RTF_UP | RTF_GATEWAY) {
            continue;
        }
        let Ok(gw_raw) = u32::from_str_radix(gateway_hex, 16) else {
            continue;
        };
        // /proc/net/route stores IPv4 addresses as host-endian 32-bit hex values on x86/ARM LE.
        let gateway = Ipv4Addr::from(gw_raw.to_le_bytes());
        if gateway.is_unspecified() {
            continue;
        }
        let metric = metric_str.parse::<u32>().unwrap_or(u32::MAX);
        let candidate = LinuxDefaultRoute {
            interface: iface.to_owned(),
            gateway: IpAddr::V4(gateway),
            metric,
        };
        if best.as_ref().is_none_or(|curr| candidate.metric < curr.metric) {
            best = Some(candidate);
        }
    }
    best
}

/// Parses `ip -4 route show default` or `ip -6 route show default` output.
pub fn parse_ip_route_default(output: &str) -> Option<LinuxDefaultRoute> {
    let mut best: Option<LinuxDefaultRoute> = None;
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.first().copied() != Some("default") {
            continue;
        }
        let mut gateway: Option<IpAddr> = None;
        let mut interface: Option<String> = None;
        let mut metric = 0u32;

        let mut i = 1;
        while i < tokens.len() {
            match tokens[i] {
                "via" => {
                    if let Some(tok) = tokens.get(i + 1) {
                        gateway = parse_ip_strip_zone(tok);
                        i += 2;
                        continue;
                    }
                }
                "dev" => {
                    if let Some(tok) = tokens.get(i + 1) {
                        interface = Some((*tok).to_owned());
                        i += 2;
                        continue;
                    }
                }
                "metric" => {
                    if let Some(tok) = tokens.get(i + 1) {
                        if let Ok(m) = tok.parse::<u32>() {
                            metric = m;
                        }
                        i += 2;
                        continue;
                    }
                }
                _ => {}
            }
            i += 1;
        }

        let (Some(gateway), Some(interface)) = (gateway, interface) else {
            continue;
        };
        if gateway.is_unspecified() {
            continue;
        }
        let candidate = LinuxDefaultRoute {
            interface,
            gateway,
            metric,
        };
        if best.as_ref().is_none_or(|curr| candidate.metric < curr.metric) {
            best = Some(candidate);
        }
    }
    best
}

/// Parses nameserver entries from `/etc/resolv.conf`, ignoring comments and duplicates.
pub fn parse_resolv_conf(content: &str) -> Vec<IpAddr> {
    let mut servers = Vec::new();
    for line in content.lines() {
        let stripped = line.split(['#', ';']).next().unwrap_or("").trim();
        let mut parts = stripped.split_whitespace();
        if parts.next() != Some("nameserver") {
            continue;
        }
        if let Some(ip_tok) = parts.next() {
            if let Some(ip) = parse_ip_strip_zone(ip_tok) {
                push_unique_ip(&mut servers, ip);
            }
        }
    }
    servers
}

/// Extracts the first usable hop >= 2 from Linux `traceroute -n` or `tracepath -n` output.
pub fn parse_traceroute_isp_hop(output: &str, gateway_ip: IpAddr) -> Option<IpAddr> {
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("traceroute")
            || trimmed.starts_with("Resume:")
            || trimmed.starts_with("Too many hops")
        {
            continue;
        }

        let mut parts = trimmed.split_whitespace();
        let Some(hop_tok) = parts.next() else {
            continue;
        };
        let hop_clean = hop_tok.trim_end_matches([':', '?']);
        let Ok(hop_num) = hop_clean.parse::<u32>() else {
            continue;
        };
        if hop_num < 2 {
            continue;
        }

        for token in parts {
            if token == "*" || token.eq_ignore_ascii_case("no") || token.eq_ignore_ascii_case("ms")
            {
                continue;
            }
            if let Some(ip) = parse_ip_strip_zone(token) {
                if is_usable_hop_ip(ip, gateway_ip) {
                    return Some(ip);
                }
            }
        }
    }
    None
}

fn inspect_linux_interface(iface: &str) -> (LinkType, bool) {
    let base = Path::new("/sys/class/net").join(iface);
    let link_type = if base.join("wireless").exists() || base.join("phy80211").exists() {
        LinkType::Wifi
    } else if matches!(
        std::fs::read_to_string(base.join("type"))
            .ok()
            .as_deref()
            .map(str::trim),
        Some("1")
    ) {
        LinkType::Ethernet
    } else {
        LinkType::Unknown
    };

    let operstate = std::fs::read_to_string(base.join("operstate"))
        .ok()
        .map(|s| s.trim().to_ascii_lowercase());
    let link_up = match operstate.as_deref() {
        Some("up") | Some("unknown") => true,
        Some(_) => false,
        None => true,
    };
    (link_type, link_up)
}

fn detect_fallback_linux_link() -> (Option<String>, LinkType, bool) {
    let Ok(entries) = std::fs::read_dir("/sys/class/net") else {
        return (None, LinkType::Unknown, false);
    };
    let mut fallback: Option<(String, LinkType)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "lo" {
            continue;
        }
        let (link_type, is_up) = inspect_linux_interface(&name);
        if is_up {
            return (Some(name), link_type, true);
        }
        if fallback.is_none() {
            fallback = Some((name, link_type));
        }
    }
    match fallback {
        Some((name, link_type)) => (Some(name), link_type, false),
        None => (None, LinkType::Unknown, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_net_route_and_picks_lowest_metric() {
        let sample = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
wlp62s0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
enp63s0\t00000000\t0100000A\t0003\t0\t0\t100\t00000000\t0\t0\t0
wlp62s0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
tun0\t00000000\t00000000\t0003\t0\t0\t10\t00000000\t0\t0\t0
";
        let route = parse_proc_net_route(sample).unwrap();
        assert_eq!(route.interface, "enp63s0");
        assert_eq!(route.gateway, "10.0.0.1".parse::<IpAddr>().unwrap());
        assert_eq!(route.metric, 100);
    }

    #[test]
    fn rejects_empty_or_malformed_proc_net_route() {
        assert!(parse_proc_net_route("").is_none());
        assert!(parse_proc_net_route("header only\nbad line\n").is_none());
        let no_gw_flag = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
eth0\t00000000\t0101A8C0\t0001\t0\t0\t100\t00000000\t0\t0\t0
";
        assert!(parse_proc_net_route(no_gw_flag).is_none());
    }

    #[test]
    fn parses_ip_route_default_for_ipv4_and_ipv6() {
        let dual = "\
default via fe80::1 dev wlp62s0 proto ra metric 600 pref medium
default via 2001:db8::1 dev eth0 proto static metric 100
";
        let route = parse_ip_route_default(dual).unwrap();
        assert_eq!(route.interface, "eth0");
        assert_eq!(route.gateway, "2001:db8::1".parse::<IpAddr>().unwrap());
        assert_eq!(route.metric, 100);

        let v6_zone = "default via fe80::1%eth0 dev eth0 metric 200\n";
        let r_zone = parse_ip_route_default(v6_zone).unwrap();
        assert_eq!(r_zone.gateway, "fe80::1".parse::<IpAddr>().unwrap());
    }

    #[test]
    fn parses_resolv_conf_ignoring_comments_and_duplicates() {
        let sample = "\
# generated by systemd-resolved
; secondary comment
nameserver 127.0.0.53
nameserver 1.1.1.1 # inline comment
nameserver 127.0.0.53
nameserver fe80::1%eth0
nameserver not-an-ip
options edns0 trust-ad
";
        assert_eq!(
            parse_resolv_conf(sample),
            vec![
                "127.0.0.53".parse::<IpAddr>().unwrap(),
                "1.1.1.1".parse::<IpAddr>().unwrap(),
                "fe80::1".parse::<IpAddr>().unwrap(),
            ]
        );
    }

    #[test]
    fn parses_traceroute_and_tracepath_isp_hop() {
        let gw: IpAddr = "192.168.1.1".parse().unwrap();
        let tr = "\
traceroute to 1.1.1.1 (1.1.1.1), 3 hops max, 60 byte packets
 1  192.168.1.1  1.123 ms
 2  *
 3  10.56.0.1  7.456 ms
";
        assert_eq!(
            parse_traceroute_isp_hop(tr, gw),
            Some("10.56.0.1".parse().unwrap())
        );

        let tp = "\
 1?: [LOCALHOST]                      pmtu 1500
 1:  192.168.1.1                                           1.016ms
 2:  192.168.100.1                                         1.292ms
 3:  10.56.0.1                                             5.489ms
     Too many hops: pmtu 1500
     Resume: pmtu 1500
";
        assert_eq!(
            parse_traceroute_isp_hop(tp, gw),
            Some("192.168.100.1".parse().unwrap())
        );

        let all_timeout = "\
 1?: [LOCALHOST] pmtu 1500
 1:  192.168.1.1  1.0ms
 2:  no reply
 3:  *
";
        assert_eq!(parse_traceroute_isp_hop(all_timeout, gw), None);
    }
}
