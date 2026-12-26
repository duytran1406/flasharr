//! Process configuration read from the environment at startup.

use std::{env, net::IpAddr, path::PathBuf};

use thiserror::Error;

use crate::http::proxy_auth::{ProxyAuthConfig, ProxyConfigError};

/// Default HTTP port, the same as the legacy server.
pub const DEFAULT_PORT: u16 = 8484;
/// Default data directory, the same as the legacy server.
pub const DEFAULT_DATA_DIR: &str = "./appData";
/// Default location of the frontend build inside the image.
pub const DEFAULT_STATIC_DIR: &str = "/app/static";

const PORT_VAR: &str = "FLASHARR_PORT";
const BT_LISTEN_PORT_VAR: &str = "FLASHARR_BT_LISTEN_PORT";
const DATA_DIR_VAR: &str = "FLASHARR_APPDATA_DIR";
const STATIC_DIR_VAR: &str = "FLASHARR_STATIC_DIR";
const CORS_ORIGINS_VAR: &str = "FLASHARR_CORS_ORIGINS";
const COOKIE_SECURE_VAR: &str = "FLASHARR_COOKIE_SECURE";

/// Settings the process needs before it can read anything from the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// TCP port the HTTP server listens on.
    pub port: u16,
    /// Optional fixed TCP port for the built-in BitTorrent engine (`FLASHARR_BT_LISTEN_PORT`),
    /// used with VPN/router port forwarding. `None` binds an ephemeral port.
    pub bt_listen_port: Option<u16>,
    /// Directory that holds the database, the key file and the logs.
    pub data_dir: PathBuf,
    /// Directory of the frontend build, served for every path outside `/api`.
    pub static_dir: PathBuf,
    /// Origins allowed to call the API from another site. Empty means no CORS
    /// headers at all, which is right when this server also serves the frontend.
    pub cors_origins: Vec<String>,
    /// Reverse proxies whose `X-Forwarded-For` and `X-Forwarded-Proto` are believed
    /// (`FLASHARR_TRUSTED_PROXIES`, comma-separated addresses). Empty by default: the
    /// client is the socket peer, and forwarded headers are ignored.
    pub trusted_proxies: Vec<IpAddr>,
    /// Marks the session cookie `Secure` (`FLASHARR_COOKIE_SECURE=true`). Default
    /// false, because a LAN install is usually reached over plain HTTP. A request
    /// that a trusted proxy marks as HTTPS gets a `Secure` cookie either way.
    pub cookie_secure: bool,
    /// M10 trusted reverse-proxy / Authelia SSO configuration (`FLASHARR_AUTH_MODE`,
    /// `FLASHARR_PROXY_USER_HEADER`, and `FLASHARR_TRUSTED_PROXIES` CIDRs).
    pub proxy_auth: ProxyAuthConfig,
}

/// Why the environment could not be turned into a [`ServerConfig`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("FLASHARR_PORT must be a port number from 1 to 65535, got {0:?}")]
    InvalidPort(String),
    #[error("FLASHARR_BT_LISTEN_PORT must be a port number from 1 to 65535, got {0:?}")]
    InvalidBtListenPort(String),
    #[error("FLASHARR_CORS_ORIGINS entries must look like https://host[:port], got {0:?}")]
    InvalidCorsOrigin(String),
    #[error("FLASHARR_TRUSTED_PROXIES entries must be IPv4/IPv6 addresses or CIDRs, got {0:?}")]
    InvalidTrustedProxy(String),
    #[error("FLASHARR_AUTH_MODE must be builtin, trusted_proxy, or hybrid, got {0:?}")]
    InvalidAuthMode(String),
    #[error("FLASHARR_PROXY_USER_HEADER must be a valid HTTP header name, got {0:?}")]
    InvalidProxyHeader(String),
    #[error("{0} must be true or false, got {1:?}")]
    InvalidBool(&'static str, String),
}

impl From<ProxyConfigError> for ConfigError {
    fn from(error: ProxyConfigError) -> Self {
        match error {
            ProxyConfigError::InvalidAuthMode(raw) => Self::InvalidAuthMode(raw),
            ProxyConfigError::InvalidProxyHeader(raw) => Self::InvalidProxyHeader(raw),
            ProxyConfigError::InvalidTrustedProxy(raw) => Self::InvalidTrustedProxy(raw),
        }
    }
}

impl ServerConfig {
    /// Reads the configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    /// Builds the configuration from any name-to-value lookup, so tests do not
    /// have to change the process environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let port = match lookup(PORT_VAR) {
            Some(raw) => parse_port(&raw)?,
            None => DEFAULT_PORT,
        };
        let bt_listen_port = match lookup(BT_LISTEN_PORT_VAR) {
            Some(raw) if !raw.trim().is_empty() => match raw.trim().parse::<u16>() {
                Ok(p) if p != 0 => Some(p),
                _ => return Err(ConfigError::InvalidBtListenPort(raw)),
            },
            _ => None,
        };
        let path_or = |var: &str, default: &str| {
            lookup(var)
                .filter(|raw| !raw.trim().is_empty())
                .map_or_else(|| PathBuf::from(default), PathBuf::from)
        };
        let cors_origins = match lookup(CORS_ORIGINS_VAR) {
            Some(raw) => parse_origins(&raw)?,
            None => Vec::new(),
        };
        let proxy_auth = ProxyAuthConfig::from_lookup(&lookup)?;
        let trusted_proxies = proxy_auth
            .trusted_proxies()
            .iter()
            .filter_map(|cidr| cidr.single_ip())
            .collect();
        let cookie_secure = match lookup(COOKIE_SECURE_VAR) {
            Some(raw) => parse_bool(COOKIE_SECURE_VAR, &raw)?,
            None => false,
        };
        Ok(Self {
            port,
            bt_listen_port,
            data_dir: path_or(DATA_DIR_VAR, DEFAULT_DATA_DIR),
            static_dir: path_or(STATIC_DIR_VAR, DEFAULT_STATIC_DIR),
            cors_origins,
            trusted_proxies,
            cookie_secure,
            proxy_auth,
        })
    }
}

fn parse_bool(var: &'static str, raw: &str) -> Result<bool, ConfigError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" | "" => Ok(false),
        _ => Err(ConfigError::InvalidBool(var, raw.to_owned())),
    }
}

fn parse_port(raw: &str) -> Result<u16, ConfigError> {
    match raw.trim().parse::<u16>() {
        Ok(port) if port != 0 => Ok(port),
        _ => Err(ConfigError::InvalidPort(raw.to_owned())),
    }
}

fn parse_origins(raw: &str) -> Result<Vec<String>, ConfigError> {
    raw.split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(|origin| {
            if is_valid_origin(origin) {
                Ok(origin.to_owned())
            } else {
                Err(ConfigError::InvalidCorsOrigin(origin.to_owned()))
            }
        })
        .collect()
}

/// An origin is a scheme, a host and an optional port: no path, query or userinfo.
fn is_valid_origin(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_graphic())
        && !rest.contains(['/', '?', '#', '@'])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup_from(
        pairs: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<String> {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    fn single(var: &'static str, value: &'static str) -> impl Fn(&str) -> Option<String> {
        move |name| (name == var).then(|| value.to_owned())
    }

    #[test]
    fn defaults_apply_when_nothing_is_set() {
        let config = ServerConfig::from_lookup(lookup_from(&[])).unwrap();
        assert_eq!(config.port, DEFAULT_PORT);
        assert_eq!(config.bt_listen_port, None);
        assert_eq!(config.data_dir, PathBuf::from(DEFAULT_DATA_DIR));
        assert_eq!(config.static_dir, PathBuf::from(DEFAULT_STATIC_DIR));
        assert!(config.cors_origins.is_empty());
    }

    #[test]
    fn bt_listen_port_parses_optional_valid_ports_and_rejects_bad_values() {
        let empty = ServerConfig::from_lookup(single("FLASHARR_BT_LISTEN_PORT", "  ")).unwrap();
        assert_eq!(empty.bt_listen_port, None);

        let valid = ServerConfig::from_lookup(single("FLASHARR_BT_LISTEN_PORT", " 32721 ")).unwrap();
        assert_eq!(valid.bt_listen_port, Some(32721));

        for bad in ["0", "70000", "abc"] {
            let err =
                ServerConfig::from_lookup(single("FLASHARR_BT_LISTEN_PORT", bad)).unwrap_err();
            assert_eq!(err, ConfigError::InvalidBtListenPort(bad.to_owned()));
        }
    }

    #[test]
    fn values_are_read_from_the_lookup() {
        let pairs = &[
            ("FLASHARR_PORT", " 8585 "),
            ("FLASHARR_APPDATA_DIR", "/appData"),
            ("FLASHARR_STATIC_DIR", "/srv/ui"),
            (
                "FLASHARR_CORS_ORIGINS",
                "https://a.example, http://b.example:5173,",
            ),
        ];
        let config = ServerConfig::from_lookup(lookup_from(pairs)).unwrap();
        assert_eq!(config.port, 8585);
        assert_eq!(config.data_dir, PathBuf::from("/appData"));
        assert_eq!(config.static_dir, PathBuf::from("/srv/ui"));
        assert_eq!(
            config.cors_origins,
            vec!["https://a.example", "http://b.example:5173"]
        );
    }

    #[test]
    fn a_bad_port_is_an_error_not_a_default() {
        for bad in ["0", "70000", "http", ""] {
            let error = ServerConfig::from_lookup(single("FLASHARR_PORT", bad)).unwrap_err();
            assert_eq!(error, ConfigError::InvalidPort(bad.to_owned()));
        }
    }

    #[test]
    fn an_empty_data_dir_falls_back_to_the_default() {
        let config = ServerConfig::from_lookup(single("FLASHARR_APPDATA_DIR", "  ")).unwrap();
        assert_eq!(config.data_dir, PathBuf::from(DEFAULT_DATA_DIR));
    }

    #[test]
    fn trusted_proxies_and_secure_cookies_default_off_and_parse() {
        let config = ServerConfig::from_lookup(lookup_from(&[])).unwrap();
        assert!(config.trusted_proxies.is_empty());
        assert!(!config.cookie_secure);
        let pairs = &[
            ("FLASHARR_TRUSTED_PROXIES", "10.0.0.1, ::1,"),
            ("FLASHARR_COOKIE_SECURE", "TRUE"),
        ];
        let config = ServerConfig::from_lookup(lookup_from(pairs)).unwrap();
        let expected: Vec<IpAddr> = vec!["10.0.0.1".parse().unwrap(), "::1".parse().unwrap()];
        assert_eq!(config.trusted_proxies, expected);
        assert!(config.cookie_secure);
        let cidr_cfg = ServerConfig::from_lookup(single(
            "FLASHARR_TRUSTED_PROXIES",
            "10.0.0.0/8, fd00::/8, 192.168.1.5",
        ))
        .unwrap();
        assert_eq!(cidr_cfg.proxy_auth.trusted_proxies().len(), 3);
        let error = ServerConfig::from_lookup(single("FLASHARR_TRUSTED_PROXIES", "10.0.0.0/33"))
            .unwrap_err();
        assert_eq!(
            error,
            ConfigError::InvalidTrustedProxy("10.0.0.0/33".into())
        );
        let error =
            ServerConfig::from_lookup(single("FLASHARR_COOKIE_SECURE", "maybe")).unwrap_err();
        assert_eq!(
            error,
            ConfigError::InvalidBool("FLASHARR_COOKIE_SECURE", "maybe".into())
        );
    }

    #[test]
    fn a_cors_origin_with_a_path_or_no_scheme_is_rejected() {
        for bad in [
            "a.example",
            "https://a.example/app",
            "https://u@a.example",
            "ftp://a",
            "https://",
        ] {
            let error =
                ServerConfig::from_lookup(single("FLASHARR_CORS_ORIGINS", bad)).unwrap_err();
            assert_eq!(error, ConfigError::InvalidCorsOrigin(bad.to_owned()));
        }
    }

    #[test]
    fn m10_proxy_auth_env_vars_parse_modes_headers_and_reject_bad_values() {
        use crate::http::proxy_auth::AuthMode;

        let default_cfg = ServerConfig::from_lookup(lookup_from(&[])).unwrap();
        assert_eq!(default_cfg.proxy_auth.auth_mode(), AuthMode::Builtin);
        assert_eq!(default_cfg.proxy_auth.proxy_user_header(), "Remote-User");
        assert!(default_cfg.proxy_auth.trusted_proxies().is_empty());

        let pairs = &[
            ("FLASHARR_AUTH_MODE", " HYBRID "),
            ("FLASHARR_PROXY_USER_HEADER", "X-Forwarded-User"),
            ("FLASHARR_TRUSTED_PROXIES", "172.18.0.0/16, ::1/128"),
        ];
        let custom = ServerConfig::from_lookup(lookup_from(pairs)).unwrap();
        assert_eq!(custom.proxy_auth.auth_mode(), AuthMode::Hybrid);
        assert_eq!(custom.proxy_auth.proxy_user_header(), "X-Forwarded-User");
        assert!(custom.proxy_auth.trusted_proxy_enabled());

        assert_eq!(
            ServerConfig::from_lookup(single("FLASHARR_AUTH_MODE", "none")).unwrap_err(),
            ConfigError::InvalidAuthMode("none".into())
        );
        assert_eq!(
            ServerConfig::from_lookup(single("FLASHARR_PROXY_USER_HEADER", "Bad Header"))
                .unwrap_err(),
            ConfigError::InvalidProxyHeader("Bad Header".into())
        );
    }
}
