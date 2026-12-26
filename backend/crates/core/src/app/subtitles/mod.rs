//! Embedded Bazarr-lite (`vi` + `en`) subtitle domain, deterministic scorer,
//! UTF-8 normalizer, and sidecar orchestration service (`KR3.3`, `ADR-0020`).

pub mod dubarr_fallback;
pub mod scorer;
pub mod service;

#[cfg(test)]
mod tests;

pub use dubarr_fallback::{DubarrSubtitleProvider, DUBARR_SUBTITLE_PROVIDER_ID};
pub use scorer::{
    rank_candidates, score_candidate, ScoredSubtitleCandidate, SubtitleScoreBreakdown,
    SubtitleVetoReason,
};
pub use service::{
    normalize_and_validate_subtitle, sidecar_path_for, EnsureSubtitlesOptions,
    EnsureSubtitlesReport, NormalizedSubtitle, SubtitleSatisfied, SubtitleService,
    MAX_SUBTITLE_BYTES,
};

#[cfg(any(test, feature = "testing"))]
pub use crate::ports::subtitles::testing_fakes::{FakeSidecarWriter, FakeSubtitleProvider};
