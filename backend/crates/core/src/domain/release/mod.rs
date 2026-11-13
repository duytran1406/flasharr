//! Releases and the candidates that offer them.
//!
//! Parsing, matching, scoring, evidence and identity were ported here in task
//! M3-2. `model.rs` holds the data; the other modules are pure functions over
//! names and torrent file lists — no I/O, no logging.

pub mod episodes;
pub mod evidence;
pub mod identity;
pub mod metainfo;
pub mod model;
pub mod parse;
pub mod quality;
pub mod score;
pub mod title_match;
pub mod tokens;

pub use evidence::{
    analyze_metainfo, build_magnet_url, EpisodeClaim, EvidenceConfidence, MappingState,
    PayloadRole, TorrentEvidence, TorrentScope,
};
pub use identity::{hosted_file_id, ReleaseIdentity};
pub use metainfo::{inspect_metainfo, is_media_path, Metainfo, MetainfoFile};
pub use model::{CacheState, Coverage, Release, ReleaseCandidate, Resolution};
pub use parse::{smart_parse, MediaType, ParsedMedia};
pub use quality::{QualityAttributes, QualityResolution, QualitySource};
pub use score::{
    calculate_match_score, episode_candidate_valid, is_valid_match, movie_candidate_valid,
    season_candidate_valid,
};
pub use title_match::{
    calculate_unified_similarity, detect_badges, extract_core_title, normalize_vietnamese,
    SimilarityResult,
};
pub use tokens::{classify_token, classify_tokens, tokenize, ClassifiedToken, TokenType};
