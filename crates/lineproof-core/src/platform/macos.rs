//! macOS unprivileged network topology and ISP first-hop discovery.

use std::net::IpAddr;
use std::time::Duration;

use crate::model::LinkType;
use crate::platform::{
    parse_ip_strip_zone, push_unique_ip, run_command_with_timeout, BoxFuture, NetworkTopology,
    PlatformError, PlatformNetwork,
};

/// Parsed default route from macOS `route -n get default`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacosDefaultRoute {
    pub interface: Option<String>,
    pub gateway: Option<IpAddr>,
}

/// Unprivileged macOS network inspector backed by `route`, `scutil`, `ifconfig`, and `traceroute`.
#[derive(Debug, Default, Clone)]
pub struct MacosNetwork;

impl PlatformNetwork for MacosNetwork {
    fn discover_topology(&self) -> BoxFuture<'_, Result<NetworkTopology, PlatformError>> {
        Box::pin(async {
            let route = match run_command_with_timeout(
                "route",
                &["-n", "get", "default"],
                Duration::from_secs(2),
            )
            .await
            {
                Ok(out) if out.success => {
                    let parsed = parse_route_get_default(&out.stdout);
                    if parsed.gateway.is_some() {
                        parsed
                    } else {
                        match run_command_with_timeout(
                            "route",
                            &["-n", "get", "-inet6", "default"],
                            Duration::from_secs(2),
                        )
                        .await
                        {
                            Ok(v6) if v6.success => parse_route_get_default(&v6.stdout),
                            _ => parsed,
                        }
                    }
                }
                _ => MacosDefaultRoute {
                    interface: None,
                    gateway: None,
                },
            };

            let dns_servers =
                match run_command_with_timeout("scutil", &["--dns"], Duration::from_secs(2)).await {
                    Ok(out) if out.success => parse_scutil_dns(&out.stdout),
                    _ => Vec::new(),
                };

            let (link_type, link_up) = if let Some(ref iface) = route.interface {
                let hw_ports = run_command_with_timeout(
                    "networksetup",
                    &["-listallhardwareports"],
                    Duration::from_secs(2),
                )
                .await
                .ok()
                .filter(|o| o.success)
                .map(|o| o.stdout);
                let ifconfig =
                    run_command_with_timeout("ifconfig", &[iface], Duration::from_secs(2))
                        .await
                        .ok()
                        .filter(|o| o.success)
                        .map(|o| o.stdout);
                parse_macos_link_type(iface, hw_ports.as_deref(), ifconfig.as_deref())
            } else {
                (LinkType::Unknown, false)
            };

            Ok(NetworkTopology {
                interface_name: route.interface,
                link_type,
                link_up,
                gateway_ip: route.gateway,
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
            let program = if target.is_ipv6() {
                "traceroute6"
            } else {
                "traceroute"
            };
            let args = ["-n", "-m", "3", "-w", "1", "-q", "1", &target_str];
            match run_command_with_timeout(program, &args, timeout).await {
                Ok(out) => Ok(parse_macos_traceroute_isp_hop(&out.stdout, gateway_ip)),
                Err(PlatformError::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
                    Ok(None)
                }
                Err(PlatformError::Timeout(_)) => Ok(None),
                Err(_) => Ok(None),
            }
        })
    }
}

/// Parses `route -n get default` (or `-inet6 default`) output, rejecting `link#N` gateways.
pub fn parse_route_get_default(output: &str) -> MacosDefaultRoute {
    let mut interface = None;
    let mut gateway = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("gateway:") {
            let tok = rest.trim();
            if !tok.starts_with("link#") {
                gateway = parse_ip_strip_zone(tok).filter(|ip| !ip.is_unspecified());
            }
        } else if let Some(rest) = trimmed.strip_prefix("interface:") {
            let tok = rest.trim();
            if !tok.is_empty() {
                interface = Some(tok.to_owned());
            }
        }
    }
    MacosDefaultRoute { interface, gateway }
}

/// Parses resolver IP addresses from `scutil --dns`, stripping zone suffixes and deduplicating.
pub fn parse_scutil_dns(output: &str) -> Vec<IpAddr> {
    let mut servers = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("nameserver[") {
            continue;
        }
        let Some((_, value)) = trimmed.split_once(':') else {
            continue;
        };
        if let Some(ip) = parse_ip_strip_zone(value.trim()) {
            push_unique_ip(&mut servers, ip);
        }
    }
    servers
}

/// Maps a macOS BSD interface name to `LinkType` and active link state.
pub fn parse_macos_link_type(
    interface: &str,
    hardware_ports: Option<&str>,
    ifconfig: Option<&str>,
) -> (LinkType, bool) {
    let mut link_type = LinkType::Unknown;
    if let Some(ports) = hardware_ports {
        let mut current_port: Option<&str> = None;
        for line in ports.lines() {
            let trimmed = line.trim();
            if let Some(port) = trimmed.strip_prefix("Hardware Port:") {
                current_port = Some(port.trim());
            } else if let Some(device) = trimmed.strip_prefix("Device:") {
                if device.trim() == interface {
                    if let Some(port) = current_port {
                        let lower = port.to_ascii_lowercase();
                        if lower.contains("wi-fi") || lower.contains("airport") {
                            link_type = LinkType::Wifi;
                        } else if lower.contains("ethernet") || lower.contains("lan") {
                            link_type = LinkType::Ethernet;
                        }
                    }
                    break;
                }
            }
        }
    }

    let link_up = match ifconfig {
        Some(text) => {
            let mut active = None;
            for line in text.lines() {
                let trimmed = line.trim();
                if let Some(status) = trimmed.strip_prefix("status:") {
                    active = Some(status.trim().eq_ignore_ascii_case("active"));
                    break;
                }
            }
            active.unwrap_or_else(|| text.contains("UP,") || text.contains("<UP"))
        }
        None => false,
    };

    (link_type, link_up)
}

/// Extracts the first usable hop >= 2 from macOS `traceroute -n` / `traceroute6 -n` output.
pub fn parse_macos_traceroute_isp_hop(output: &str, gateway_ip: IpAddr) -> Option<IpAddr> {
    crate::platform::linux::parse_traceroute_isp_hop(output, gateway_ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_route_get_default_and_skips_link_gateway() {
        let v4 = "\
   route to: default
destination: default
       mask: default
    gateway: 192.168.1.1
  interface: en0
      flags: <UP,GATEWAY,DONE,STATIC,PRCLONING,GLOBAL>
";
        let r = parse_route_get_default(v4);
        assert_eq!(r.interface.as_deref(), Some("en0"));
        assert_eq!(r.gateway, Some("192.168.1.1".parse().unwrap()));

        let link = "\
    gateway: link#12
  interface: utun3
";
        let rl = parse_route_get_default(link);
        assert_eq!(rl.interface.as_deref(), Some("utun3"));
        assert_eq!(rl.gateway, None);
    }

    #[test]
    fn parses_scutil_dns_with_ipv6_zone_and_dedup() {
        let sample = "\
DNS configuration
resolver #1
  nameserver[0] : 192.168.1.1
  nameserver[1] : fe80::1%en0
  flags    : Request A records
resolver #2
  nameserver[0] : 192.168.1.1
  nameserver[1] : 1.1.1.1
  nameserver[2] : bogus
";
        assert_eq!(
            parse_scutil_dns(sample),
            vec![
                "192.168.1.1".parse::<IpAddr>().unwrap(),
                "fe80::1".parse::<IpAddr>().unwrap(),
                "1.1.1.1".parse::<IpAddr>().unwrap(),
            ]
        );
    }

    #[test]
    fn classifies_macos_link_type_and_status() {
        let hw = "\
Hardware Port: Wi-Fi
Device: en0
Ethernet Address: 00:11:22:33:44:55

Hardware Port: USB 10/100/1000 LAN
Device: en7
Ethernet Address: 66:77:88:99:aa:bb
";
        let ifc_active = "en0: flags=8863<UP,BROADCAST,SMART,RUNNING>\n\tstatus: active\n";
        let ifc_down = "en7: flags=8822<BROADCAST,SMART>\n\tstatus: inactive\n";

        assert_eq!(
            parse_macos_link_type("en0", Some(hw), Some(ifc_active)),
            (LinkType::Wifi, true)
        );
        assert_eq!(
            parse_macos_link_type("en7", Some(hw), Some(ifc_down)),
            (LinkType::Ethernet, false)
        );
    }

    #[test]
    fn parses_macos_traceroute_isp_hop() {
        let gw: IpAddr = "192.168.1.1".parse().unwrap();
        let out = "\
traceroute to 1.1.1.1 (1.1.1.1), 3 hops max, 52 byte packets
 1  192.168.1.1  1.451 ms
 2  10.20.30.1  8.112 ms
";
        assert_eq!(
            parse_macos_traceroute_isp_hop(out, gw),
            Some("10.20.30.1".parse().unwrap())
        );
    }
}
