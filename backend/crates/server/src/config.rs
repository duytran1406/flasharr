//! Process configuration read from the environment at startup.

use std::{env, path::PathBuf};

use thiserror::Error;

/// Default HTTP port, the same as the legacy server.
pub const DEFAULT_PORT: u16 = 8484;
/// Default data directory, the same as the legacy server.
pub const DEFAULT_DATA_DIR: &str = "./appData";

const PORT_VAR: &str = "FLASHARR_PORT";
const DATA_DIR_VAR: &str = "FLASHARR_APPDATA_DIR";

/// Settings the process needs before it can read anything from the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// TCP port the HTTP server listens on.
    pub port: u16,
    /// Directory that holds the database, the key file and the logs.
    pub data_dir: PathBuf,
}

/// Why the environment could not be turned into a [`ServerConfig`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("FLASHARR_PORT must be a port number from 1 to 65535, got {0:?}")]
    InvalidPort(String),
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
        let data_dir = lookup(DATA_DIR_VAR)
            .filter(|raw| !raw.trim().is_empty())
            .map_or_else(|| PathBuf::from(DEFAULT_DATA_DIR), PathBuf::from);
        Ok(Self { port, data_dir })
    }
}

fn parse_port(raw: &str) -> Result<u16, ConfigError> {
    match raw.trim().parse::<u16>() {
        Ok(port) if port != 0 => Ok(port),
        _ => Err(ConfigError::InvalidPort(raw.to_owned())),
    }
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

    #[test]
    fn defaults_apply_when_nothing_is_set() {
        let config = ServerConfig::from_lookup(lookup_from(&[])).unwrap();
        assert_eq!(config.port, DEFAULT_PORT);
        assert_eq!(config.data_dir, PathBuf::from(DEFAULT_DATA_DIR));
    }

    #[test]
    fn values_are_read_from_the_lookup() {
        let pairs = &[
            ("FLASHARR_PORT", " 8585 "),
            ("FLASHARR_APPDATA_DIR", "/appData"),
        ];
        let config = ServerConfig::from_lookup(lookup_from(pairs)).unwrap();
        assert_eq!(config.port, 8585);
        assert_eq!(config.data_dir, PathBuf::from("/appData"));
    }

    #[test]
    fn a_bad_port_is_an_error_not_a_default() {
        for bad in ["0", "70000", "http", ""] {
            let error = ServerConfig::from_lookup(move |name| {
                (name == "FLASHARR_PORT").then(|| bad.to_owned())
            })
            .unwrap_err();
            assert_eq!(error, ConfigError::InvalidPort(bad.to_owned()));
        }
    }

    #[test]
    fn an_empty_data_dir_falls_back_to_the_default() {
        let config =
            ServerConfig::from_lookup(lookup_from(&[("FLASHARR_APPDATA_DIR", "  ")])).unwrap();
        assert_eq!(config.data_dir, PathBuf::from(DEFAULT_DATA_DIR));
    }
}
