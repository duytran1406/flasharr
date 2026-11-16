//! SABnzbd query parameter extraction (emulation.md E45).

use serde::Deserialize;

/// SABnzbd parameters parsed from query or form data.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SabParams {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub output: Option<String>,
    #[serde(default)]
    pub apikey: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub nzbname: Option<String>,
    #[serde(default)]
    pub cat: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub nzo_id: Option<String>,
    #[serde(default)]
    pub start: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

fn default_mode() -> String {
    "queue".to_owned()
}
