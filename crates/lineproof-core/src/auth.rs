//! Localhost-first authentication policy and constant-time LAN Bearer token verification.

use std::fmt;
use std::fmt::Write as _;
use std::io::Write as _;
use std::net::SocketAddr;
use std::path::Path;

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Minimum accepted length for user-supplied LAN Bearer tokens.
pub const MIN_LAN_TOKEN_LEN: usize = 32;

/// Errors returned while configuring or rotating LAN pairing tokens.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("non-loopback listen address {0} requires a LAN bearer token")]
    MissingTokenForLan(SocketAddr),
    #[error("LAN bearer token must be at least {MIN_LAN_TOKEN_LEN} non-whitespace characters")]
    InvalidToken,
    #[error("failed to read or write token file: {0}")]
    Io(#[from] std::io::Error),
    #[error("CSPRNG failure: {0}")]
    Random(String),
}

/// Active authentication policy applied across HTTP and SSE API endpoints.
#[derive(Clone)]
pub enum AuthMode {
    LocalhostOpen,
    LanBearer { token_hash: [u8; 32] },
}

impl fmt::Debug for AuthMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LocalhostOpen => f.write_str("AuthMode::LocalhostOpen"),
            Self::LanBearer { .. } => f.write_str("AuthMode::LanBearer(<redacted>)"),
        }
    }
}

impl AuthMode {
    /// Derives the fail-closed auth policy for `addr`.
    ///
    /// Loopback binds default to open local access unless a token is explicitly supplied via
    /// [`Self::require_bearer`]. Non-loopback binds always require a valid Bearer token.
    pub fn for_listen_addr(addr: SocketAddr, token: Option<&str>) -> Result<Self, AuthError> {
        if addr.ip().is_loopback() {
            Ok(Self::LocalhostOpen)
        } else {
            let tok = token
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or(AuthError::MissingTokenForLan(addr))?;
            Self::require_bearer(tok)
        }
    }

    /// Requires a Bearer token whose SHA-256 digest is compared in constant time.
    pub fn require_bearer(token: &str) -> Result<Self, AuthError> {
        let trimmed = token.trim();
        if trimmed.len() < MIN_LAN_TOKEN_LEN || trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
            return Err(AuthError::InvalidToken);
        }
        Ok(Self::LanBearer {
            token_hash: hash_token(trimmed),
        })
    }

    /// Verifies an HTTP `Authorization` header against this auth policy.
    pub fn verify_bearer_token(&self, auth_header: Option<&str>) -> bool {
        match self {
            Self::LocalhostOpen => true,
            Self::LanBearer { token_hash } => {
                let Some(header) = auth_header else {
                    return false;
                };
                let Some(provided) = parse_bearer(header) else {
                    return false;
                };
                // Hashing both sides guarantees a fixed 32-byte constant-time comparison with no length leak.
                let provided_hash = hash_token(provided);
                token_hash.ct_eq(&provided_hash).into()
            }
        }
    }
}

/// Generates a 256-bit cryptographically random hex token (64 lowercase hex characters).
pub fn generate_token() -> Result<String, AuthError> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|e| AuthError::Random(e.to_string()))?;
    let mut out = String::with_capacity(64);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

/// Loads an existing token from `path` or atomically generates and persists a new one.
pub fn load_or_create_token(path: &Path) -> Result<String, AuthError> {
    if path.exists() {
        let existing = std::fs::read_to_string(path)?;
        let trimmed = existing.trim();
        if trimmed.len() >= MIN_LAN_TOKEN_LEN && !trimmed.bytes().any(|b| b.is_ascii_whitespace()) {
            return Ok(trimmed.to_owned());
        }
        return Err(AuthError::InvalidToken);
    }
    rotate_token(path)
}

/// Generates a fresh 256-bit token and atomically replaces `path` with owner-only permissions.
pub fn rotate_token(path: &Path) -> Result<String, AuthError> {
    let token = generate_token()?;
    write_secret_file(path, &format!("{token}\n"))?;
    Ok(token)
}

fn parse_bearer(header: &str) -> Option<&str> {
    let trimmed = header.trim();
    if trimmed.len() < 7 {
        return None;
    }
    let (scheme, rest) = trimmed.split_at(6);
    if !scheme.eq_ignore_ascii_case("bearer") || !rest.starts_with(' ') {
        return None;
    }
    let token = rest.trim();
    if token.is_empty() || token.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    Some(token)
}

fn hash_token(token: &str) -> [u8; 32] {
    let digest = Sha256::digest(token.as_bytes());
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn write_secret_file(path: &Path, content: &str) -> Result<(), AuthError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("lan-token");
    let nonce = generate_token()?;
    let tmp_path = parent.join(format!(".{file_name}.{}.tmp", &nonce[..12]));

    let mut file = create_restricted_file(&tmp_path)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    drop(file);

    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(AuthError::Io(err));
    }
    Ok(())
}

#[cfg(unix)]
fn create_restricted_file(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn create_restricted_file(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_allows_open_and_lan_fails_closed_without_token() {
        let loopback: SocketAddr = "127.0.0.1:7420".parse().unwrap();
        let lan: SocketAddr = "0.0.0.0:7420".parse().unwrap();
        let tok = generate_token().unwrap();

        let local = AuthMode::for_listen_addr(loopback, None).unwrap();
        assert!(local.verify_bearer_token(None));

        assert!(matches!(
            AuthMode::for_listen_addr(lan, None),
            Err(AuthError::MissingTokenForLan(_))
        ));
        assert!(matches!(
            AuthMode::for_listen_addr(lan, Some("short")),
            Err(AuthError::InvalidToken)
        ));

        let lan_auth = AuthMode::for_listen_addr(lan, Some(&tok)).unwrap();
        assert!(!format!("{lan_auth:?}").contains(&tok));
        assert!(lan_auth.verify_bearer_token(Some(&format!("Bearer {tok}"))));
        assert!(lan_auth.verify_bearer_token(Some(&format!("bearer {tok}"))));
        assert!(!lan_auth.verify_bearer_token(None));
        assert!(!lan_auth.verify_bearer_token(Some(&tok)));
        assert!(!lan_auth.verify_bearer_token(Some("Basic abcdef")));
        assert!(!lan_auth.verify_bearer_token(Some("Bearer wrong")));
        assert!(!lan_auth.verify_bearer_token(Some(&format!("Bearer {tok}x"))));
    }

    #[test]
    fn rotate_and_load_token_writes_unique_64_hex_with_0600_mode() {
        let dir = std::env::temp_dir().join(format!("lineproof-auth-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("lan-token");

        let first = load_or_create_token(&path).unwrap();
        assert_eq!(first.len(), 64);
        assert!(first.bytes().all(|b| b.is_ascii_hexdigit()));

        let loaded = load_or_create_token(&path).unwrap();
        assert_eq!(loaded, first);

        let rotated = rotate_token(&path).unwrap();
        assert_eq!(rotated.len(), 64);
        assert_ne!(rotated, first);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
