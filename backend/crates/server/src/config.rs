//! Process configuration read from the environment at startup.

use std::{env, path::PathBuf};

use thiserror::Error;

/// Default HTTP port, the same as the legacy server.
pub const DEFAULT_PORT: u16 = 8484;
/// Default data directory, the same as the legacy server.
pub const DEFAULT_DATA_DIR: &str = "./appData";
/// Default location of the frontend build inside the image.
pub const DEFAULT_STATIC_DIR: &str = "/app/static";

const PORT_VAR: &str = "FLASHARR_PORT";
const DATA_DIR_VAR: &str = "FLASHARR_APPDATA_DIR";
const STATIC_DIR_VAR: &str = "FLASHARR_STATIC_DIR";
const CORS_ORIGINS_VAR: &str = "FLASHARR_CORS_ORIGINS";

/// Settings the process needs before it can read anything from the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// TCP port the HTTP server listens on.
    pub port: u16,
    /// Directory that holds the database, the key file and the logs.
    pub data_dir: PathBuf,
    /// Directory of the frontend build, served for every path outside `/api`.
    pub static_dir: PathBuf,
    /// Origins allowed to call the API from another site. Empty means no CORS
    /// headers at all, which is right when this server also serves the frontend.
    pub cors_origins: Vec<String>,
}

/// Why the environment could not be turned into a [`ServerConfig`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("FLASHARR_PORT must be a port number from 1 to 65535, got {0:?}")]
    InvalidPort(String),
    #[error("FLASHARR_CORS_ORIGINS entries must look like https://host[:port], got {0:?}")]
    InvalidCorsOrigin(String),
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
        let path_or = |var: &str, default: &str| {
            lookup(var)
                .filter(|raw| !raw.trim().is_empty())
                .map_or_else(|| PathBuf::from(default), PathBuf::from)
        };
        let cors_origins = match lookup(CORS_ORIGINS_VAR) {
            Some(raw) => parse_origins(&raw)?,
            None => Vec::new(),
        };
        Ok(Self {
            port,
            data_dir: path_or(DATA_DIR_VAR, DEFAULT_DATA_DIR),
            static_dir: path_or(STATIC_DIR_VAR, DEFAULT_STATIC_DIR),
            cors_origins,
        })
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
        assert_eq!(config.data_dir, PathBuf::from(DEFAULT_DATA_DIR));
        assert_eq!(config.static_dir, PathBuf::from(DEFAULT_STATIC_DIR));
        assert!(config.cors_origins.is_empty());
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
}
