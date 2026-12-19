//! Deterministic privacy redaction for IPs, MAC addresses, SSIDs, and hostnames.

use std::collections::BTreeSet;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::str::FromStr;

use serde_json::Value;

/// Replacement marker emitted for redacted IPv4 and IPv6 addresses.
pub const REDACTED_IP: &str = "[REDACTED-IP]";
/// Replacement marker emitted for redacted IEEE 802 MAC addresses.
pub const REDACTED_MAC: &str = "[REDACTED-MAC]";
/// Replacement marker emitted for redacted Wi-Fi SSID names.
pub const REDACTED_SSID: &str = "[REDACTED-SSID]";
/// Replacement marker emitted for redacted hostnames and FQDNs.
pub const REDACTED_HOST: &str = "[REDACTED-HOST]";

const HOSTNAME_TLDS: &[&str] = &[
    "local", "lan", "home", "arpa", "internal", "corp", "com", "net", "org", "io", "dev", "edu",
    "gov", "co", "uk", "ph", "de", "jp", "au", "ca", "fr", "nl", "us", "app", "cloud", "isp",
    "router",
];

/// Explicit identifiers discovered at runtime that must always be masked in Privacy Mode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RedactionContext {
    pub known_ips: BTreeSet<String>,
    pub known_macs: BTreeSet<String>,
    pub known_ssids: BTreeSet<String>,
    pub known_hostnames: BTreeSet<String>,
}

/// Deterministic redactor applied across HTML, CSV, JSON bundles, and support scripts.
#[derive(Debug, Clone, Default)]
pub struct Redactor {
    known_ips: Vec<String>,
    known_macs: Vec<String>,
    known_ssids: Vec<String>,
    known_hostnames: Vec<String>,
}

impl Redactor {
    /// Builds a redactor ordered longest-first per identifier class to prevent partial masks.
    pub fn new(ctx: RedactionContext) -> Self {
        Self {
            known_ips: sort_longest_first(ctx.known_ips),
            known_macs: sort_longest_first(ctx.known_macs),
            known_ssids: sort_longest_first(ctx.known_ssids),
            known_hostnames: sort_longest_first(ctx.known_hostnames),
        }
    }

    /// Masks known and pattern-matched sensitive identifiers in `input`.
    pub fn redact_text(&self, input: &str) -> String {
        if input.is_empty() {
            return String::new();
        }
        let mut out = input.to_owned();
        for mac in &self.known_macs {
            out = replace_ascii_case_insensitive(&out, mac, REDACTED_MAC);
        }
        for ssid in &self.known_ssids {
            out = replace_ascii_case_insensitive(&out, ssid, REDACTED_SSID);
        }
        for ip in &self.known_ips {
            out = replace_ascii_case_insensitive(&out, ip, REDACTED_IP);
        }
        for host in &self.known_hostnames {
            out = replace_ascii_case_insensitive(&out, host, REDACTED_HOST);
        }

        out = redact_ssid_kv(&out);
        out = redact_macs(&out);
        out = redact_bracketed_ipv6(&out);
        out = redact_ip_tokens(&out);
        redact_hostnames(&out)
    }

    /// Masks an optional string field when present.
    pub fn redact_opt(&self, input: Option<&str>) -> Option<String> {
        input.map(|s| self.redact_text(s))
    }

    /// Recursively masks only JSON string leaves, preserving keys and numeric structure.
    pub fn redact_json_value(&self, value: &Value) -> Value {
        match value {
            Value::String(s) => Value::String(self.redact_text(s)),
            Value::Array(items) => {
                Value::Array(items.iter().map(|v| self.redact_json_value(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.redact_json_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

fn sort_longest_first(items: BTreeSet<String>) -> Vec<String> {
    let mut out: Vec<String> = items
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    out.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    out
}

fn replace_ascii_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || needle.len() > haystack.len() {
        return haystack.to_owned();
    }
    let hay_bytes = haystack.as_bytes();
    let needle_bytes = needle.as_bytes();
    let mut result = String::with_capacity(haystack.len());
    let mut i = 0;
    while i < hay_bytes.len() {
        if i + needle_bytes.len() <= hay_bytes.len()
            && hay_bytes[i..i + needle_bytes.len()].eq_ignore_ascii_case(needle_bytes)
            && haystack.is_char_boundary(i)
            && haystack.is_char_boundary(i + needle_bytes.len())
        {
            result.push_str(replacement);
            i += needle_bytes.len();
        } else {
            let ch = haystack[i..].chars().next().expect("valid utf-8 boundary");
            result.push(ch);
            i += ch.len_utf8();
        }
    }
    result
}

fn redact_ssid_kv(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        let is_ssid_kv = (starts_with_ci(&bytes[i..], b"ssid:")
            || starts_with_ci(&bytes[i..], b"ssid="))
            && (i == 0 || !is_ident_char(bytes[i - 1]));
        let matched_prefix = is_ssid_kv.then_some(5);

        if let Some(prefix_len) = matched_prefix {
            out.push_str(&input[i..i + prefix_len]);
            i += prefix_len;
            while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
                out.push(bytes[i] as char);
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                out.push(quote as char);
                i += 1;
                let value_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                if i > value_start {
                    let val = &input[value_start..i];
                    if val != REDACTED_SSID {
                        out.push_str(REDACTED_SSID);
                    } else {
                        out.push_str(val);
                    }
                }
                if i < bytes.len() && bytes[i] == quote {
                    out.push(quote as char);
                    i += 1;
                }
            } else if let Some(end) = find_redacted_marker_end(input, i) {
                out.push_str(&input[i..end]);
                i = end;
            } else {
                let value_start = i;
                while i < bytes.len()
                    && !matches!(
                        bytes[i],
                        b' ' | b'\t' | b'\r' | b'\n' | b',' | b';' | b')' | b']' | b'"' | b'\''
                    )
                {
                    i += 1;
                }
                if i > value_start {
                    out.push_str(REDACTED_SSID);
                }
            }
        } else {
            let ch = input[i..].chars().next().expect("valid utf-8 boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out
}

fn redact_macs(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        if i + 17 <= bytes.len() && is_mac_at(bytes, i) {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let next_ok = i + 17 == bytes.len() || !bytes[i + 17].is_ascii_alphanumeric();
            if prev_ok && next_ok {
                out.push_str(REDACTED_MAC);
                i += 17;
                continue;
            }
        }
        let ch = input[i..].chars().next().expect("valid utf-8 boundary");
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn is_mac_at(bytes: &[u8], start: usize) -> bool {
    let sep = bytes[start + 2];
    if sep != b':' && sep != b'-' {
        return false;
    }
    for group in 0..6 {
        let pos = start + group * 3;
        if !bytes[pos].is_ascii_hexdigit() || !bytes[pos + 1].is_ascii_hexdigit() {
            return false;
        }
        if group < 5 && bytes[pos + 2] != sep {
            return false;
        }
    }
    true
}

fn redact_bracketed_ipv6(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(rel_close) = input[i + 1..].find(']') {
                let inner = &input[i + 1..i + 1 + rel_close];
                let core = inner.split('%').next().unwrap_or(inner);
                if Ipv6Addr::from_str(core).is_ok() {
                    let mut end = i + 1 + rel_close + 1;
                    if end < bytes.len() && bytes[end] == b':' {
                        let port_start = end + 1;
                        let mut p = port_start;
                        while p < bytes.len() && bytes[p].is_ascii_digit() {
                            p += 1;
                        }
                        if p > port_start {
                            end = p;
                        }
                    }
                    out.push_str(REDACTED_IP);
                    i = end;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().expect("valid utf-8 boundary");
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn redact_ip_tokens(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(end) = find_redacted_marker_end(input, i) {
                out.push_str(&input[i..end]);
                i = end;
                continue;
            }
        }

        if is_ip_candidate_char(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_ip_candidate_char(bytes[i]) {
                i += 1;
            }
            // Consume full interface zone IDs (e.g. `%eth0`, `%enp3s0`) so IPv6 link-local tokens stay intact.
            if i < bytes.len() && bytes[i] == b'%' {
                i += 1;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
                {
                    i += 1;
                }
            }
            let raw_token = &input[start..i];
            let (core, trailing_punct) = trim_trailing_delimiters(raw_token);
            let prev_is_ident = start > 0 && bytes[start - 1].is_ascii_alphanumeric();
            let next_pos = start + core.len();
            let next_is_ident = next_pos < bytes.len() && bytes[next_pos].is_ascii_alphanumeric();
            if !prev_is_ident && !next_is_ident && is_ip_or_ip_port(core) {
                out.push_str(REDACTED_IP);
                out.push_str(trailing_punct);
            } else {
                out.push_str(raw_token);
            }
        } else {
            let ch = input[i..].chars().next().expect("valid utf-8 boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out
}

fn is_ip_or_ip_port(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let no_zone = token.split('%').next().unwrap_or(token);
    if Ipv4Addr::from_str(no_zone).is_ok() || Ipv6Addr::from_str(no_zone).is_ok() {
        return true;
    }
    if let Some((addr_part, port_part)) = no_zone.rsplit_once(':') {
        if !port_part.is_empty()
            && port_part.bytes().all(|b| b.is_ascii_digit())
            && port_part.parse::<u16>().is_ok()
            && Ipv4Addr::from_str(addr_part).is_ok()
        {
            return true;
        }
    }
    false
}

fn redact_hostnames(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(end) = find_redacted_marker_end(input, i) {
                out.push_str(&input[i..end]);
                i = end;
                continue;
            }
        }

        if is_host_char(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_host_char(bytes[i]) {
                i += 1;
            }
            let raw_token = &input[start..i];
            let (core, trailing_punct) = trim_trailing_delimiters(raw_token);
            if looks_like_hostname(core) {
                out.push_str(REDACTED_HOST);
                out.push_str(trailing_punct);
            } else {
                out.push_str(raw_token);
            }
        } else {
            let ch = input[i..].chars().next().expect("valid utf-8 boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out
}

fn looks_like_hostname(token: &str) -> bool {
    if token.len() < 4 || !token.contains('.') {
        return false;
    }
    if token.starts_with('.') || token.ends_with('.') || token.contains("..") {
        return false;
    }
    let labels: Vec<&str> = token.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let tld = labels.last().expect("non-empty").to_ascii_lowercase();
    if !HOSTNAME_TLDS.contains(&tld.as_str()) {
        return false;
    }
    let has_alpha_host = labels[..labels.len() - 1]
        .iter()
        .any(|l| l.bytes().any(|b| b.is_ascii_alphabetic()));
    if !has_alpha_host {
        return false;
    }
    labels.iter().all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

fn find_redacted_marker_end(input: &str, start: usize) -> Option<usize> {
    let rest = &input[start..];
    for marker in [REDACTED_IP, REDACTED_MAC, REDACTED_SSID, REDACTED_HOST] {
        if rest.starts_with(marker) {
            return Some(start + marker.len());
        }
    }
    None
}

fn trim_trailing_delimiters(token: &str) -> (&str, &str) {
    let trimmed = token.trim_end_matches(['.', ':', ',', ';']);
    (trimmed, &token[trimmed.len()..])
}

fn starts_with_ci(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes.len() >= prefix.len() && bytes[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn is_ip_candidate_char(b: u8) -> bool {
    b.is_ascii_hexdigit() || b == b'.' || b == b':'
}

fn is_host_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'.'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_ipv4_ipv6_mac_ssid_and_hostnames_without_corrupting_hashes() {
        let mut ctx = RedactionContext::default();
        ctx.known_ssids.insert("HomeFiber5G".to_owned());
        ctx.known_hostnames.insert("office-gw.custom".to_owned());
        let redactor = Redactor::new(ctx);

        let sha = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let raw = format!(
            "gw=192.168.1.1 isp=10.56.0.1 pub=203.0.113.45 anycast=1.1.1.1:443 \
             v6=2001:db8::1 link=fe80::1ff:fe23:4567:890a%eth0 bracket=[2001:db8::9]:443 \
             mac1=de:ad:be:ef:01:23 mac2=AA-BB-CC-DD-EE-FF ssid=HomeFiber5G \
             kv=\"SSID: SecretNet\" host=cpe-44.isp.net local=thinkpad.local custom=office-gw.custom \
             ver=0.1.0 rtt=21.4ms ts=12:34:56 file=evidence.lineproof.json hash={sha}"
        );
        let cleaned = redactor.redact_text(&raw);

        for secret in [
            "192.168.1.1",
            "10.56.0.1",
            "203.0.113.45",
            "1.1.1.1",
            "2001:db8::1",
            "fe80::1ff:fe23:4567:890a",
            "2001:db8::9",
            "de:ad:be:ef:01:23",
            "AA-BB-CC-DD-EE-FF",
            "HomeFiber5G",
            "SecretNet",
            "cpe-44.isp.net",
            "thinkpad.local",
            "office-gw.custom",
        ] {
            assert!(
                !cleaned.contains(secret),
                "leaked sensitive token `{secret}` in `{cleaned}`"
            );
        }

        assert!(cleaned.contains(REDACTED_IP));
        assert!(cleaned.contains(REDACTED_MAC));
        assert!(cleaned.contains(REDACTED_SSID));
        assert!(cleaned.contains(REDACTED_HOST));
        assert!(cleaned.contains("ver=0.1.0"));
        assert!(cleaned.contains("rtt=21.4ms"));
        assert!(cleaned.contains("ts=12:34:56"));
        assert!(cleaned.contains("file=evidence.lineproof.json"));
        assert!(cleaned.contains(sha));
    }

    #[test]
    fn redacts_json_leaves_and_preserves_numbers_and_keys() {
        let mut ctx = RedactionContext::default();
        ctx.known_ssids.insert("CorpWiFi".to_owned());
        let redactor = Redactor::new(ctx);

        let value = serde_json::json!({
            "gateway_ip": "192.168.0.1",
            "rtt_ms": 14.2,
            "note": "Dropped on CorpWiFi via cpe-1.isp.net (AA:BB:CC:DD:EE:FF)"
        });
        let redacted = redactor.redact_json_value(&value);
        assert_eq!(redacted["gateway_ip"], REDACTED_IP);
        assert_eq!(redacted["rtt_ms"], 14.2);
        let note = redacted["note"].as_str().unwrap();
        assert!(!note.contains("CorpWiFi"));
        assert!(!note.contains("cpe-1.isp.net"));
        assert!(!note.contains("AA:BB:CC:DD:EE:FF"));
    }
}
