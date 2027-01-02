//! Direct stream & HLS [`LinkResolver`] with expired-link re-materialization.
//!
//! Resolves `Locator::Stream` (non-DASH) into [`DirectLink`]s for
//! `flasharr-engine`, forwarding sanitized `proxyHeaders.request` headers,
//! auto-detecting HLS playlists even when the URL omits `.m3u8`, and
//! re-querying the originating [`SearchSource`] when a signed stream expires.

use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::ProviderId,
        locator::{Locator, SensitiveUrl, StreamFormat, StreamHeader},
        media::{MediaRef, Target},
        CoreError, ErrorClass, Timestamp,
    },
    ports::{
        DirectLink, DirectLinkKind, LinkResolver, RawCandidate, ResolveOutcome, SearchQuery,
        SearchSource,
    },
};
use reqwest::{
    header::{self, HeaderMap, HeaderName, HeaderValue},
    Method, Response, StatusCode, Url,
};

use crate::common::{http, net_guard};

use super::{
    filename::{parse_content_disposition, sanitize_filename},
    resolver::{parse_content_range_total, SsrfPolicy},
};

/// Default [`ProviderId`] for the built-in stream resolver.
pub const STREAM_PROVIDER_ID: &str = "direct_stream";

/// Assumed short freshness hint for ephemeral stream URLs.
pub const STREAM_LINK_LIFETIME: Duration = Duration::from_secs(30 * 60);

const PROVIDER: &str = "Direct Stream";
const USER_AGENT: &str = concat!("Flasharr/", env!("CARGO_PKG_VERSION"));
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REMEMBERED_CONTEXTS: usize = 1_000;
const SNIFF_BYTES: usize = 512;
const MAX_REMATERIALIZE_PROBES: usize = 3;

const BLOCKED_HEADERS: &[&str] = &[
    "host",
    "range",
    "content-length",
    "connection",
    "transfer-encoding",
    "te",
    "upgrade",
    "proxy-authorization",
];

/// Callback returning the currently enabled [`SearchSource`] instances.
pub type SearchSourceLookup = Arc<dyn Fn() -> Vec<Arc<dyn SearchSource>> + Send + Sync>;

#[derive(Debug, Clone)]
struct StreamRefreshContext {
    origin_url: String,
    format: StreamFormat,
    is_hls: bool,
    required_headers: Vec<StreamHeader>,
    ip_bound: bool,
    source_id: Option<String>,
    stream_label: Option<String>,
    media: Option<MediaRef>,
    target: Option<Target>,
    title: Option<String>,
    file_name: String,
}

#[derive(Debug)]
struct StreamProbe {
    final_url: Url,
    kind: DirectLinkKind,
    reusable: bool,
    size_bytes: Option<u64>,
    disposition: Option<String>,
    content_type: Option<String>,
}

#[derive(Debug)]
struct ResolvedTarget {
    pin: Option<(String, Vec<SocketAddr>)>,
}

/// Resolves `Locator::Stream` (HLS and direct HTTP video) with SSRF checks and
/// expired-link re-materialization against the originating search source.
pub struct StreamResolver {
    id: ProviderId,
    ssrf_policy: SsrfPolicy,
    sources: SearchSourceLookup,
    contexts: Mutex<(HashMap<String, StreamRefreshContext>, VecDeque<String>)>,
}

impl StreamResolver {
    /// Creates a new resolver wired to a dynamic search-source lookup.
    pub fn new(id: ProviderId, sources: SearchSourceLookup) -> Self {
        Self {
            id,
            ssrf_policy: SsrfPolicy::Strict,
            sources,
            contexts: Mutex::new((HashMap::new(), VecDeque::new())),
        }
    }

    /// Creates a resolver with the default [`STREAM_PROVIDER_ID`] and no search sources.
    pub fn default_standalone() -> Self {
        let id = match ProviderId::new(STREAM_PROVIDER_ID) {
            Ok(id) => id,
            Err(_) => unreachable!("STREAM_PROVIDER_ID is non-empty"),
        };
        Self::new(id, Arc::new(Vec::new))
    }

    /// Overrides the SSRF policy (for local fake-server tests).
    #[must_use]
    pub fn with_ssrf_policy(mut self, policy: SsrfPolicy) -> Self {
        self.ssrf_policy = policy;
        self
    }

    async fn resolve_with_retry(&self, ctx: StreamRefreshContext) -> Result<DirectLink, CoreError> {
        match self.probe_to_link(&ctx, &ctx.origin_url).await {
            Ok(link) => Ok(link),
            Err(error) if should_rematerialize(&error) && ctx.media.is_some() => {
                tracing::info!(
                    source_id = ?ctx.source_id,
                    class = ?error.class(),
                    "stream link failed initial probe; attempting re-materialization"
                );
                self.rematerialize(&ctx, &ctx.origin_url).await
            }
            Err(error) => Err(error),
        }
    }

    async fn probe_to_link(
        &self,
        ctx: &StreamRefreshContext,
        raw_url: &str,
    ) -> Result<DirectLink, CoreError> {
        let parsed = validate_stream_url(raw_url)?;
        let probe = tokio::time::timeout(
            net_guard::FETCH_TIMEOUT,
            self.probe_stream(&parsed, &ctx.required_headers, ctx.is_hls, ctx.format),
        )
        .await
        .map_err(|_| CoreError::transient(format!("{PROVIDER}: stream probe timed out")))??;

        let file_name = if ctx.file_name.is_empty() {
            derive_stream_filename(
                probe.kind,
                ctx.format,
                ctx.title.as_deref(),
                ctx.stream_label.as_deref(),
                ctx.media.as_ref(),
                ctx.target.as_ref(),
                probe.disposition.as_deref(),
                probe.content_type.as_deref(),
                &probe.final_url,
            )
        } else {
            ctx.file_name.clone()
        };

        let final_str = probe.final_url.to_string();
        let mut stored = ctx.clone();
        stored.file_name.clone_from(&file_name);
        self.remember(&final_str, stored);

        Ok(DirectLink {
            url: SensitiveUrl::new(final_str),
            file_name,
            size_bytes: probe.size_bytes,
            expires_at: Some(expiry()),
            reusable: probe.reusable,
            checksum: None,
            headers: ctx.required_headers.clone(),
            stream_kind: probe.kind,
        })
    }

    async fn rematerialize(
        &self,
        ctx: &StreamRefreshContext,
        failed_url: &str,
    ) -> Result<DirectLink, CoreError> {
        let Some(media) = ctx.media.clone() else {
            return Err(CoreError::transient(
                "Stream link expired and no media context is available to refresh it.",
            ));
        };
        let query = SearchQuery {
            media,
            target: ctx.target.unwrap_or(Target::Movie),
            aliases: Vec::new(),
        };
        let candidates = self.collect_fresh_candidates(ctx, &query, failed_url).await;
        if candidates.is_empty() {
            return Err(CoreError::transient(
                "Stream link expired and no fresh stream candidate was found.",
            ));
        }

        let failed_host = host_of(failed_url);
        let mut scored: Vec<(i32, StreamCandidateInfo)> = candidates
            .into_iter()
            .map(|c| (score_candidate(ctx, &c, failed_host.as_deref(), failed_url), c))
            .collect();
        scored.sort_by_key(|a| std::cmp::Reverse(a.0));

        for (_, cand) in scored.into_iter().take(MAX_REMATERIALIZE_PROBES) {
            let mut next_ctx = ctx.clone();
            next_ctx.origin_url.clone_from(&cand.url);
            next_ctx.format = cand.format;
            next_ctx.is_hls = cand.is_hls;
            next_ctx.required_headers = cand.headers;
            next_ctx.ip_bound = cand.ip_bound;
            if cand.source_id.is_some() {
                next_ctx.source_id = cand.source_id;
            }
            if cand.stream_label.is_some() {
                next_ctx.stream_label = cand.stream_label;
            }
            match self.probe_to_link(&next_ctx, &next_ctx.origin_url).await {
                Ok(mut fresh) => {
                    if !ctx.file_name.is_empty() {
                        fresh.file_name.clone_from(&ctx.file_name);
                    }
                    return Ok(fresh);
                }
                Err(err) => {
                    tracing::debug!(
                        class = ?err.class(),
                        "re-materialized candidate failed probe; trying next"
                    );
                }
            }
        }
        Err(CoreError::transient(
            "Stream link expired and no fresh working stream could be re-materialized right now.",
        ))
    }

    async fn collect_fresh_candidates(
        &self,
        ctx: &StreamRefreshContext,
        query: &SearchQuery,
        failed_url: &str,
    ) -> Vec<StreamCandidateInfo> {
        let mut sources = (self.sources)();
        if let Some(ref wanted) = ctx.source_id {
            sources.sort_by_key(|s| usize::from(s.id().as_str() != wanted));
        }

        let mut preferred_found = Vec::new();
        let mut fallback_found = Vec::new();
        for source in sources {
            let src_id = source.id().as_str().to_owned();
            let raw = match source.search(query).await {
                Ok(items) => items,
                Err(err) => {
                    tracing::debug!(source = %src_id, %err, "search source failed during stream refresh");
                    continue;
                }
            };
            let streams = extract_stream_candidates(raw, &src_id);
            let is_preferred = ctx.source_id.as_deref() == Some(src_id.as_str());
            if is_preferred {
                preferred_found.extend(streams);
                let has_new_url = preferred_found.iter().any(|c| c.url != failed_url);
                if has_new_url {
                    return preferred_found;
                }
            } else {
                fallback_found.extend(streams);
            }
        }
        preferred_found.extend(fallback_found);
        preferred_found
    }

    async fn probe_stream(
        &self,
        initial: &Url,
        req_headers: &[StreamHeader],
        is_hls_hint: bool,
        _format: StreamFormat,
    ) -> Result<StreamProbe, CoreError> {
        let (final_url, resp) = self
            .send_guarded(Method::GET, initial, Some("bytes=0-0"), req_headers)
            .await?;
        let status = resp.status();
        if matches!(
            status,
            StatusCode::RANGE_NOT_SATISFIABLE
                | StatusCode::METHOD_NOT_ALLOWED
                | StatusCode::NOT_IMPLEMENTED
                | StatusCode::BAD_REQUEST
        ) {
            let retry = self
                .send_guarded(Method::GET, &final_url, None, req_headers)
                .await?;
            return classify_probe_response(retry.0, retry.1, is_hls_hint).await;
        }
        if !status.is_success() {
            return Err(classify_status("stream probe", &resp));
        }
        classify_probe_response(final_url, resp, is_hls_hint).await
    }

    async fn send_guarded(
        &self,
        method: Method,
        initial: &Url,
        range: Option<&str>,
        req_headers: &[StreamHeader],
    ) -> Result<(Url, Response), CoreError> {
        let mut current = initial.clone();
        let mut pin = self.resolve_and_check(&current).await?;

        for hop in 0..=net_guard::MAX_REDIRECTS {
            let client = build_pinned_client(&pin)?;
            let mut req = client.request(method.clone(), current.clone());
            if let Some(range_val) = range {
                req = req.header(header::RANGE, range_val);
            }
            let same_origin = http::same_origin(initial, &current);
            req = apply_stream_headers(req, req_headers, same_origin);
            let resp = req
                .send()
                .await
                .map_err(|err| http::transport_error(PROVIDER, "stream probe", &err))?;
            if !resp.status().is_redirection() {
                return Ok((current, resp));
            }
            if hop == net_guard::MAX_REDIRECTS {
                return Err(CoreError::invalid("redirect rejected: too many hops"));
            }
            let next = next_redirect_target(&current, &resp)?;
            pin = self.resolve_and_check(&next).await?;
            current = next;
        }
        Err(CoreError::invalid("redirect rejected: too many hops"))
    }

    async fn resolve_and_check(&self, url: &Url) -> Result<ResolvedTarget, CoreError> {
        ensure_clean_http_url(url)?;
        let raw_host = url
            .host_str()
            .ok_or_else(|| CoreError::invalid("fetch rejected: no host"))?;
        let unbracketed = raw_host
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .unwrap_or(raw_host);
        let port = url.port_or_known_default().unwrap_or(443);
        let (pin, ips) = if let Ok(ip) = unbracketed.parse::<IpAddr>() {
            (None, vec![ip])
        } else {
            let addrs = net_guard::resolve(unbracketed, port).await?;
            let ips = addrs.iter().map(SocketAddr::ip).collect();
            (Some((unbracketed.to_owned(), addrs)), ips)
        };
        let check_needed = match &self.ssrf_policy {
            SsrfPolicy::Strict => true,
            SsrfPolicy::AllowOrigin(origin) => !http::same_origin(origin, url),
            SsrfPolicy::AllowPrivate => false,
        };
        if check_needed {
            net_guard::check_resolved(ips)?;
        }
        Ok(ResolvedTarget { pin })
    }

    fn remember(&self, active_url: &str, ctx: StreamRefreshContext) {
        let mut guard = self.contexts.lock().unwrap_or_else(PoisonError::into_inner);
        let (map, order) = &mut *guard;
        if map.insert(active_url.to_owned(), ctx).is_none() {
            order.push_back(active_url.to_owned());
        }
        while order.len() > REMEMBERED_CONTEXTS {
            if let Some(oldest) = order.pop_front() {
                map.remove(&oldest);
            }
        }
    }

    fn context_of(&self, active_url: &str) -> Option<StreamRefreshContext> {
        let guard = self.contexts.lock().unwrap_or_else(PoisonError::into_inner);
        guard.0.get(active_url).cloned()
    }
}

#[async_trait]
impl LinkResolver for StreamResolver {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn handles(&self, locator: &Locator) -> bool {
        let Locator::Stream {
            url,
            is_dash: false,
            ..
        } = locator
        else {
            return false;
        };
        let Ok(parsed) = Url::parse(url.expose().trim()) else {
            return false;
        };
        matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some_and(|h| !h.is_empty())
    }

    async fn resolve(&self, locator: &Locator) -> Result<ResolveOutcome, CoreError> {
        self.resolve_with_context(locator, None, None, None, &[])
            .await
    }

    async fn resolve_with_context(
        &self,
        locator: &Locator,
        media: Option<&MediaRef>,
        target: Option<&Target>,
        title: Option<&str>,
        _selected_files: &[String],
    ) -> Result<ResolveOutcome, CoreError> {
        let Locator::Stream {
            url,
            format,
            is_hls,
            is_dash,
            required_headers,
            ip_bound,
            source_id,
            stream_label,
        } = locator
        else {
            return Err(CoreError::unavailable(
                "Stream resolver handles direct stream URLs only.",
            ));
        };
        if *is_dash {
            return Err(CoreError::permanent(
                "DASH (.mpd) streams are not yet supported for file downloads.",
            ));
        }
        let ctx = StreamRefreshContext {
            origin_url: url.expose().trim().to_owned(),
            format: *format,
            is_hls: *is_hls,
            required_headers: required_headers.clone(),
            ip_bound: *ip_bound,
            source_id: source_id.clone(),
            stream_label: stream_label.clone(),
            media: media.cloned(),
            target: target.copied(),
            title: title.map(str::to_owned),
            file_name: String::new(),
        };
        let link = self.resolve_with_retry(ctx).await?;
        Ok(ResolveOutcome::Ready(vec![link]))
    }

    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError> {
        let current_url = link.url.expose();
        let Some(ctx) = self.context_of(current_url) else {
            let fallback = StreamRefreshContext {
                origin_url: current_url.to_owned(),
                format: if link.stream_kind == DirectLinkKind::Hls {
                    StreamFormat::Hls
                } else {
                    StreamFormat::Unknown
                },
                is_hls: link.stream_kind == DirectLinkKind::Hls,
                required_headers: link.headers.clone(),
                ip_bound: false,
                source_id: None,
                stream_label: None,
                media: None,
                target: None,
                title: None,
                file_name: link.file_name.clone(),
            };
            return self.probe_to_link(&fallback, current_url).await;
        };
        if ctx.media.is_some() {
            return self.rematerialize(&ctx, current_url).await;
        }
        let mut fresh = self.probe_to_link(&ctx, &ctx.origin_url).await?;
        if !link.file_name.is_empty() {
            fresh.file_name.clone_from(&link.file_name);
        }
        Ok(fresh)
    }

    async fn release(&self, _locator: &Locator) -> Result<(), CoreError> {
        Ok(())
    }
}

struct StreamCandidateInfo {
    url: String,
    format: StreamFormat,
    is_hls: bool,
    headers: Vec<StreamHeader>,
    ip_bound: bool,
    source_id: Option<String>,
    stream_label: Option<String>,
}

fn extract_stream_candidates(raw: Vec<RawCandidate>, src_id: &str) -> Vec<StreamCandidateInfo> {
    raw.into_iter()
        .filter_map(|cand| {
            let Locator::Stream {
                url,
                format,
                is_hls,
                is_dash: false,
                required_headers,
                ip_bound,
                source_id,
                stream_label,
            } = cand.locator
            else {
                return None;
            };
            Some(StreamCandidateInfo {
                url: url.expose().trim().to_owned(),
                format,
                is_hls,
                headers: required_headers,
                ip_bound,
                source_id: source_id.or_else(|| Some(src_id.to_owned())),
                stream_label: stream_label.or(Some(cand.name)),
            })
        })
        .collect()
}

fn score_candidate(
    ctx: &StreamRefreshContext,
    cand: &StreamCandidateInfo,
    failed_host: Option<&str>,
    failed_url: &str,
) -> i32 {
    let mut score = 0;
    if cand.url != failed_url {
        score += 200;
    }
    if ctx.source_id.is_some() && ctx.source_id == cand.source_id {
        score += 1_000;
    }
    if let (Some(a), Some(b)) = (&ctx.stream_label, &cand.stream_label) {
        if a.eq_ignore_ascii_case(b) {
            score += 500;
        }
    }
    if cand.is_hls == ctx.is_hls {
        score += 300;
    }
    if failed_host.is_some() && host_of(&cand.url).as_deref() == failed_host {
        score += 150;
    }
    if cand.format == ctx.format {
        score += 50;
    }
    score
}

async fn classify_probe_response(
    final_url: Url,
    mut resp: Response,
    is_hls_hint: bool,
) -> Result<StreamProbe, CoreError> {
    let status = resp.status();
    if !status.is_success() {
        return Err(classify_status("stream probe", &resp));
    }
    let content_type = header_str(resp.headers(), header::CONTENT_TYPE);
    let ct_low = content_type.as_deref().unwrap_or("").to_ascii_lowercase();
    let disposition = header_str(resp.headers(), header::CONTENT_DISPOSITION);
    let reusable = status == StatusCode::PARTIAL_CONTENT
        || header_str(resp.headers(), header::ACCEPT_RANGES)
            .is_some_and(|v| v.eq_ignore_ascii_case("bytes"));
    let size_bytes = if status == StatusCode::PARTIAL_CONTENT {
        parse_content_range_total(resp.headers())
    } else {
        header_str(resp.headers(), header::CONTENT_LENGTH)
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&n| n > 0)
    };

    let prefix = read_prefix(&mut resp, SNIFF_BYTES).await;
    let text_prefix = std::str::from_utf8(&prefix).unwrap_or("").trim_start();
    let text_low = text_prefix.to_ascii_lowercase();

    if ct_low.contains("dash+xml") || text_low.contains("<mpd") {
        return Err(CoreError::permanent(
            "DASH (.mpd) streams are not supported for file downloads.",
        ));
    }
    let looks_hls = is_hls_hint
        || ct_low.contains("mpegurl")
        || ct_low.contains("vnd.apple.mpegurl")
        || text_prefix.starts_with("#EXTM3U")
        || path_ends_with_ext(&final_url, ".m3u8");
    if looks_hls {
        return Ok(StreamProbe {
            final_url,
            kind: DirectLinkKind::Hls,
            reusable: true,
            size_bytes: None,
            disposition,
            content_type,
        });
    }
    if ct_low.contains("text/html")
        || ct_low.contains("application/json")
        || text_low.starts_with("<!doctype html")
        || text_low.starts_with("<html")
        || text_low.starts_with('{')
    {
        return Err(CoreError::transient(
            "Stream host returned an error document instead of media.",
        ));
    }

    Ok(StreamProbe {
        final_url,
        kind: DirectLinkKind::File,
        reusable,
        size_bytes,
        disposition,
        content_type,
    })
}

async fn read_prefix(resp: &mut Response, max_bytes: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(max_bytes);
    while out.len() < max_bytes {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                let take = (max_bytes - out.len()).min(chunk.len());
                out.extend_from_slice(&chunk[..take]);
            }
            _ => break,
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn derive_stream_filename(
    kind: DirectLinkKind,
    format: StreamFormat,
    title: Option<&str>,
    stream_label: Option<&str>,
    media: Option<&MediaRef>,
    target: Option<&Target>,
    disposition: Option<&str>,
    content_type: Option<&str>,
    final_url: &Url,
) -> String {
    if kind == DirectLinkKind::File {
        if let Some(name) = disposition.and_then(parse_content_disposition) {
            if has_video_ext(&name) {
                return name;
            }
        }
    }
    let base = media_stem(title, stream_label, media, target, final_url);
    let stem = strip_known_ext(&base);
    let clean = sanitize_filename(stem).unwrap_or_else(|| "stream".to_owned());
    let ext = match kind {
        DirectLinkKind::Hls => "mkv",
        DirectLinkKind::File => {
            if format == StreamFormat::Mkv
                || content_type
                    .is_some_and(|ct| ct.to_ascii_lowercase().contains("matroska"))
                || path_ends_with_ext(final_url, ".mkv")
            {
                "mkv"
            } else {
                "mp4"
            }
        }
    };
    format!("{clean}.{ext}")
}

fn media_stem(
    title: Option<&str>,
    stream_label: Option<&str>,
    media: Option<&MediaRef>,
    target: Option<&Target>,
    final_url: &Url,
) -> String {
    if let Some(m) = media {
        let mut s = m.title.trim().to_owned();
        if let Some(year) = m.year {
            s.push_str(&format!(" ({year})"));
        }
        if let Some(Target::Episode { season, episode }) = target {
            s.push_str(&format!(" S{season:02}E{episode:02}"));
        }
        if !s.trim().is_empty() {
            return s;
        }
    }
    title
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("Stream from "))
        .or_else(|| stream_label.map(str::trim).filter(|s| !s.is_empty()))
        .map(str::to_owned)
        .unwrap_or_else(|| {
            final_url
                .host_str()
                .map(|h| format!("stream-{h}"))
                .unwrap_or_else(|| "stream".to_owned())
        })
}

fn strip_known_ext(name: &str) -> &str {
    let low = name.to_ascii_lowercase();
    for ext in [".m3u8", ".mpd", ".mkv", ".mp4", ".m4v", ".ts", ".webm"] {
        if low.ends_with(ext) && name.len() > ext.len() {
            return &name[..name.len() - ext.len()];
        }
    }
    name
}

fn has_video_ext(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    [".mkv", ".mp4", ".m4v", ".webm", ".avi", ".mov", ".ts"]
        .iter()
        .any(|ext| low.ends_with(ext))
}

fn path_ends_with_ext(url: &Url, ext: &str) -> bool {
    url.path().to_ascii_lowercase().ends_with(ext)
}

fn should_rematerialize(error: &CoreError) -> bool {
    matches!(
        error.class(),
        ErrorClass::Auth | ErrorClass::NotFound | ErrorClass::Transient
    )
}

fn apply_stream_headers(
    mut req: reqwest::RequestBuilder,
    headers: &[StreamHeader],
    same_origin: bool,
) -> reqwest::RequestBuilder {
    for h in headers {
        let lower = h.name.trim().to_ascii_lowercase();
        if lower.is_empty() || BLOCKED_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        if !same_origin && matches!(lower.as_str(), "cookie" | "authorization") {
            continue;
        }
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(h.name.trim().as_bytes()),
            HeaderValue::from_str(h.value.trim()),
        ) {
            req = req.header(name, val);
        }
    }
    req
}

fn validate_stream_url(raw: &str) -> Result<Url, CoreError> {
    let url = Url::parse(raw.trim())
        .map_err(|_| CoreError::invalid(format!("{PROVIDER}: invalid URL")))?;
    ensure_clean_http_url(&url)?;
    Ok(url)
}

fn ensure_clean_http_url(url: &Url) -> Result<(), CoreError> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(
            "fetch rejected: scheme is not http or https",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(
            "fetch rejected: URL carries embedded user credentials",
        ));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::invalid("fetch rejected: URL has no host"));
    }
    Ok(())
}

fn build_pinned_client(target: &ResolvedTarget) -> Result<reqwest::Client, CoreError> {
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(net_guard::FETCH_TIMEOUT)
        .user_agent(USER_AGENT);
    if let Some((host, addrs)) = &target.pin {
        builder = builder.resolve_to_addrs(host, addrs);
    }
    builder
        .build()
        .map_err(|_| CoreError::permanent(format!("{PROVIDER}: HTTP client build failed")))
}

fn next_redirect_target(current: &Url, resp: &Response) -> Result<Url, CoreError> {
    let location = resp
        .headers()
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| CoreError::invalid("redirect rejected: missing Location header"))?;
    let next = current
        .join(location.trim())
        .map_err(|_| CoreError::invalid("redirect rejected: malformed Location header"))?;
    ensure_clean_http_url(&next)?;
    Ok(next)
}

fn classify_status(op: &str, resp: &Response) -> CoreError {
    let code = resp.status().as_u16();
    match resp.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            CoreError::auth(format!("{PROVIDER}: {op} refused (HTTP {code})"))
        }
        StatusCode::NOT_FOUND | StatusCode::GONE => {
            CoreError::not_found(format!("{PROVIDER}: {op} expired or missing (HTTP {code})"))
        }
        StatusCode::TOO_MANY_REQUESTS => {
            let secs = header_str(resp.headers(), header::RETRY_AFTER)
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(15);
            CoreError::rate_limited(
                Duration::from_secs(secs.clamp(1, 300)),
                format!("{PROVIDER}: {op} rate-limited (HTTP 429)"),
            )
        }
        s if s.is_server_error() || s == StatusCode::REQUEST_TIMEOUT => {
            CoreError::transient(format!("{PROVIDER}: {op} failed (HTTP {code})"))
        }
        _ => CoreError::invalid(format!("{PROVIDER}: {op} rejected (HTTP {code})")),
    }
}

fn header_str(headers: &HeaderMap, name: HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn host_of(raw_url: &str) -> Option<String> {
    Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
}

fn expiry() -> Timestamp {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        .saturating_add(STREAM_LINK_LIFETIME.as_secs());
    Timestamp(i64::try_from(secs).unwrap_or(i64::MAX))
}
