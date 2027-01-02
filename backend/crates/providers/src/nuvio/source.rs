use super::{
    manifest::{self, Manifest},
    mapper,
    sandbox::{QuickJsSandbox, SandboxExecutor},
};
use async_trait::async_trait;
use flasharr_core::{
    domain::{CoreError, ids::SourceId, media::Target},
    ports::search::{RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use reqwest::Url;
use serde_json::{Value, json};

pub struct NuvioSource {
    id: SourceId,
    manifest_url: Url,
    sandbox: QuickJsSandbox,
}

impl NuvioSource {
    /// No network or script execution during construction.
    pub fn new(id: SourceId, config: Value) -> Result<Self, CoreError> {
        let raw = config
            .get("manifest_url")
            .and_then(Value::as_str)
            .ok_or_else(|| CoreError::invalid("Nuvio: manifest_url required"))?;
        Ok(Self {
            id,
            manifest_url: manifest::public_https(raw)?,
            sandbox: QuickJsSandbox,
        })
    }

    pub async fn test(&self) -> Result<(), CoreError> {
        self.load().await?;
        Ok(())
    }
    async fn load(&self) -> Result<Manifest, CoreError> {
        let bytes = manifest::fetch(&self.manifest_url, manifest::MAX_MANIFEST_BYTES).await?;
        Manifest::parse(&bytes, &self.manifest_url)
    }
}

#[async_trait]
impl SearchSource for NuvioSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }
    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            season_packs: false,
            needs_external_ids: true,
        }
    }
    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        let Some(tmdb) = query.media.ids.tmdb.filter(|id| *id > 0) else {
            return Ok(Vec::new());
        };
        let (kind, season, episode) = match query.target {
            Target::Movie => ("movie", None, None),
            Target::Episode { season, episode } if episode > 0 => {
                ("tv", Some(season), Some(episode))
            }
            _ => return Ok(Vec::new()),
        };
        let manifest = self.load().await?;
        let selected: Vec<_> = manifest
            .scrapers
            .iter()
            .filter(|entry| {
                entry.enabled && entry.supported_types.iter().any(|value| value == kind)
            })
            .collect();
        if selected.len() > 16 {
            return Err(CoreError::invalid(
                "Nuvio: at most 16 enabled providers per search",
            ));
        }
        let mut candidates = Vec::new();
        for entry in selected {
            let url = entry.script_url(&self.manifest_url)?;
            let bytes = manifest::fetch(&url, manifest::MAX_SCRIPT_BYTES).await?;
            let script = String::from_utf8(bytes)
                .map_err(|_| CoreError::invalid("Nuvio: script must be UTF-8"))?;
            let result = self
                .sandbox
                .execute(&script, json!([tmdb.to_string(), kind, season, episode]))
                .await?;
            candidates.extend(mapper::map(
                &result,
                &self.id,
                &entry.name,
                &query.media.title,
            )?);
        }
        Ok(candidates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_is_validated_without_io() -> Result<(), CoreError> {
        let id = SourceId::new("fixture")?;
        for config in [
            json!({}),
            json!({"manifest_url":"http://example.com/manifest.json"}),
            json!({"manifest_url":"https://127.0.0.1/manifest.json"}),
        ] {
            assert!(NuvioSource::new(id.clone(), config).is_err());
        }
        let source = NuvioSource::new(
            id.clone(),
            json!({"manifest_url":"https://example.com/manifest.json"}),
        )?;
        assert_eq!(source.id(), id);
        assert!(!source.capabilities().season_packs);
        Ok(())
    }
}
