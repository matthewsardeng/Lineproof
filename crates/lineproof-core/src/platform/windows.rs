//! Windows unprivileged network topology and ISP first-hop discovery.

use std::net::IpAddr;
use std::time::Duration;

use crate::model::LinkType;
use crate::platform::{
    is_usable_hop_ip, parse_ip_strip_zone, push_unique_ip, run_command_with_timeout, BoxFuture,
    NetworkTopology, PlatformError, PlatformNetwork,
};

/// Parsed default route selected from `route print`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsDefaultRoute {
    pub gateway: IpAddr,
    pub interface_ip: Option<IpAddr>,
    pub metric: u32,
}

/// Unprivileged Windows network inspector backed by `route`, `ipconfig`, and `tracert`.
#[derive(Debug, Default, Clone)]
pub struct WindowsNetwork;

impl PlatformNetwork for WindowsNetwork {
    fn discover_topology(&self) -> BoxFuture<'_, Result<NetworkTopology, PlatformError>> {
        Box::pin(async {
            let route = match run_command_with_timeout(
                "route",
                &["print", "-4"],
                Duration::from_secs(3),
            )
            .await
            {
                Ok(out) if out.success => parse_route_print(&out.stdout),
                _ => None,
            };

            let route = match route {
                Some(r) => Some(r),
                None => match run_command_with_timeout(
                    "route",
                    &["print", "-6"],
                    Duration::from_secs(3),
                )
                .await
                {
                    Ok(out) if out.success => parse_route_print(&out.stdout),
                    _ => None,
                },
            };

            let ipconfig =
                run_command_with_timeout("ipconfig", &["/all"], Duration::from_secs(3))
                    .await
                    .ok()
                    .filter(|o| o.success)
                    .map(|o| o.stdout);

            let dns_servers = ipconfig
                .as_deref()
                .map(parse_ipconfig_dns)
                .unwrap_or_default();
            let (link_type, link_up) = ipconfig
                .as_deref()
                .map(|text| {
                    parse_ipconfig_link_status(text, route.as_ref().and_then(|r| r.interface_ip))
                })
                .unwrap_or((LinkType::Unknown, route.is_some()));

            Ok(NetworkTopology {
                interface_name: route
                    .as_ref()
                    .and_then(|r| r.interface_ip.map(|ip| ip.to_string())),
                link_type,
                link_up,
                gateway_ip: route.map(|r| r.gateway),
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
            let args = ["-d", "-h", "3", "-w", "1000", &target_str];
            match run_command_with_timeout("tracert", &args, timeout).await {
                Ok(out) => Ok(parse_tracert_isp_hop(&out.stdout, gateway_ip)),
                Err(PlatformError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                    Ok(None)
                }
                Err(PlatformError::Timeout(_)) => Ok(None),
                Err(_) => Ok(None),
            }
        })
    }
}

/// Parses Windows `route print` output for IPv4 `0.0.0.0 0.0.0.0` or IPv6 `::/0` default routes.
pub fn parse_route_print(output: &str) -> Option<WindowsDefaultRoute> {
    let mut best_v4: Option<WindowsDefaultRoute> = None;
    let mut best_v6: Option<WindowsDefaultRoute> = None;

    for line in output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 5 && fields[0] == "0.0.0.0" && fields[1] == "0.0.0.0" {
            if fields[2].eq_ignore_ascii_case("On-link") {
                continue;
            }
            let Some(gateway) = parse_ip_strip_zone(fields[2]).filter(|ip| !ip.is_unspecified())
            else {
                continue;
            };
            let interface_ip = parse_ip_strip_zone(fields[3]);
            let metric = fields[4].parse::<u32>().unwrap_or(u32::MAX);
            let candidate = WindowsDefaultRoute {
                gateway,
                interface_ip,
                metric,
            };
            if best_v4
                .as_ref()
                .is_none_or(|curr| candidate.metric < curr.metric)
            {
                best_v4 = Some(candidate);
            }
            continue;
        }

        if fields.len() >= 4 && fields[2] == "::/0" {
            if fields[3].eq_ignore_ascii_case("On-link") {
                continue;
            }
            let Some(gateway) = parse_ip_strip_zone(fields[3]).filter(|ip| !ip.is_unspecified())
            else {
                continue;
            };
            let metric = fields[1].parse::<u32>().unwrap_or(u32::MAX);
            let candidate = WindowsDefaultRoute {
                gateway,
                interface_ip: None,
                metric,
            };
            if best_v6
                .as_ref()
                .is_none_or(|curr| candidate.metric < curr.metric)
            {
                best_v6 = Some(candidate);
            }
        }
    }

    best_v4.or(best_v6)
}

/// Parses DNS resolver entries from `ipconfig /all`, including indented continuation lines.
pub fn parse_ipconfig_dns(output: &str) -> Vec<IpAddr> {
    let mut servers = Vec::new();
    let mut in_dns_block = false;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            in_dns_block = false;
            continue;
        }
        if trimmed.starts_with("DNS Servers") {
            if let Some((_, value)) = trimmed.split_once(':') {
                in_dns_block = true;
                if let Some(ip) = parse_ip_strip_zone(value.trim()) {
                    push_unique_ip(&mut servers, ip);
                }
            }
            continue;
        }
        if in_dns_block {
            if trimmed.contains(':') {
                if let Some(ip) = parse_ip_strip_zone(trimmed) {
                    push_unique_ip(&mut servers, ip);
                    continue;
                }
                in_dns_block = false;
            } else if let Some(ip) = parse_ip_strip_zone(trimmed) {
                push_unique_ip(&mut servers, ip);
            } else {
                in_dns_block = false;
            }
        }
    }

    servers
}

/// Determines `LinkType` and active state from `ipconfig /all`, matching `interface_ip` when available.
pub fn parse_ipconfig_link_status(output: &str, interface_ip: Option<IpAddr>) -> (LinkType, bool) {
    struct AdapterSection {
        link_type: LinkType,
        disconnected: bool,
        matched_ip: bool,
    }

    let mut sections: Vec<AdapterSection> = Vec::new();
    let mut current: Option<AdapterSection> = None;

    for line in output.lines() {
        let is_header = !line.starts_with(' ') && !line.starts_with('\t') && line.ends_with(':');
        if is_header {
            if let Some(sec) = current.take() {
                sections.push(sec);
            }
            let lower = line.to_ascii_lowercase();
            let link_type = if lower.contains("wireless lan adapter") || lower.contains("wi-fi") {
                LinkType::Wifi
            } else if lower.contains("ethernet adapter") {
                LinkType::Ethernet
            } else {
                LinkType::Unknown
            };
            current = Some(AdapterSection {
                link_type,
                disconnected: false,
                matched_ip: false,
            });
            continue;
        }

        let Some(sec) = current.as_mut() else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.to_ascii_lowercase().contains("media disconnected") {
            sec.disconnected = true;
        }
        if let Some(target_ip) = interface_ip {
            if trimmed.starts_with("IPv4 Address") || trimmed.starts_with("IPv6 Address") {
                if let Some((_, val)) = trimmed.split_once(':') {
                    let clean = val.split('(').next().unwrap_or(val).trim();
                    if parse_ip_strip_zone(clean) == Some(target_ip) {
                        sec.matched_ip = true;
                    }
                }
            }
        }
    }

    if let Some(sec) = current.take() {
        sections.push(sec);
    }

    if let Some(matched) = sections.iter().find(|s| s.matched_ip) {
        return (matched.link_type, !matched.disconnected);
    }
    if let Some(connected) = sections
        .iter()
        .find(|s| !s.disconnected && s.link_type != LinkType::Unknown)
    {
        return (connected.link_type, true);
    }
    (LinkType::Unknown, false)
}

/// Extracts the first usable hop >= 2 from Windows `tracert -d` output.
pub fn parse_tracert_isp_hop(output: &str, gateway_ip: IpAddr) -> Option<IpAddr> {
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("Tracing route")
            || trimmed.starts_with("over a maximum")
            || trimmed.starts_with("Trace complete")
        {
            continue;
        }

        let mut parts = trimmed.split_whitespace();
        let Some(hop_tok) = parts.next() else {
            continue;
        };
        let Ok(hop_num) = hop_tok.parse::<u32>() else {
            continue;
        };
        if hop_num < 2 {
            continue;
        }

        for token in parts {
            if token == "*"
                || token.eq_ignore_ascii_case("ms")
                || token.eq_ignore_ascii_case("request")
                || token.eq_ignore_ascii_case("timed")
                || token.eq_ignore_ascii_case("out.")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_route_print_v4_lowest_metric_and_skips_on_link() {
        let sample = "\
IPv4 Route Table
===========================================================================
Active Routes:
Network Destination        Netmask          Gateway       Interface  Metric
          0.0.0.0          0.0.0.0         On-link     192.168.1.10     10
          0.0.0.0          0.0.0.0      192.168.1.1    192.168.1.10     35
          0.0.0.0          0.0.0.0         10.0.0.1       10.0.0.20     20
";
        let route = parse_route_print(sample).unwrap();
        assert_eq!(route.gateway, "10.0.0.1".parse::<IpAddr>().unwrap());
        assert_eq!(route.interface_ip, Some("10.0.0.20".parse().unwrap()));
        assert_eq!(route.metric, 20);
    }

    #[test]
    fn parses_route_print_v6_fallback() {
        let sample = "\
IPv6 Route Table
 If Metric Network Destination      Gateway
  9    281 ::/0                     fe80::1
";
        let route = parse_route_print(sample).unwrap();
        assert_eq!(route.gateway, "fe80::1".parse::<IpAddr>().unwrap());
    }

    #[test]
    fn parses_ipconfig_dns_and_link_status() {
        let sample = "\
Ethernet adapter Ethernet:

   Media State . . . . . . . . . . . : Media disconnected

Wireless LAN adapter Wi-Fi:

   IPv4 Address. . . . . . . . . . . : 192.168.1.50(Preferred)
   DNS Servers . . . . . . . . . . . : 192.168.1.1
                                       1.1.1.1
                                       fe80::1%12
   NetBIOS over Tcpip. . . . . . . . : Enabled
";
        assert_eq!(
            parse_ipconfig_dns(sample),
            vec![
                "192.168.1.1".parse::<IpAddr>().unwrap(),
                "1.1.1.1".parse::<IpAddr>().unwrap(),
                "fe80::1".parse::<IpAddr>().unwrap(),
            ]
        );
        assert_eq!(
            parse_ipconfig_link_status(sample, Some("192.168.1.50".parse().unwrap())),
            (LinkType::Wifi, true)
        );
    }

    #[test]
    fn parses_tracert_isp_hop_with_sub_ms_and_timeouts() {
        let gw: IpAddr = "192.168.1.1".parse().unwrap();
        let sample = "\
Tracing route to 1.1.1.1 over a maximum of 3 hops

  1    <1 ms    <1 ms    <1 ms  192.168.1.1
  2     *        *        *     Request timed out.
  3    12 ms    11 ms    13 ms  10.44.0.1

Trace complete.
";
        assert_eq!(
            parse_tracert_isp_hop(sample, gw),
            Some("10.44.0.1".parse().unwrap())
        );
    }
}
