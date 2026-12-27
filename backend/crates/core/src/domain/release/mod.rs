//! Releases and the candidates that offer them.
//!
//! Parsing, matching, scoring, evidence and identity were ported here in task
//! M3-2. `model.rs` holds the data; the other modules are pure functions over
//! names and torrent file lists — no I/O, no logging.

pub(crate) mod claims;
pub mod episodes;
pub mod evidence;
pub mod file_select;
pub mod identity;
pub mod metainfo;
pub mod model;
pub mod parse;
pub mod quality;
mod regex_util;
pub mod score;
pub mod title_match;
pub mod tokens;
pub mod vietnamese;

pub use evidence::{
    analyze_metainfo, analyze_pack_files, EpisodeClaim, EvidenceConfidence, MappingState,
    PayloadRole, TorrentEvidence, TorrentScope,
};
pub use file_select::{
    episode_in_season_context, explicit_season_in_path, find_dangerous_files, has_playable_video,
    is_dangerous_file, is_sample_or_extra, is_video_file, normalize_selected_path,
    parse_episode_coordinates, select_torrent_file_indices, DANGEROUS_EXTS,
};
pub use identity::{build_magnet_url, hosted_file_id, ReleaseIdentity};
pub use metainfo::{inspect_metainfo, is_media_path, Metainfo, MetainfoFile};
pub use model::{CacheState, Coverage, Release, ReleaseCandidate, Resolution};
pub use parse::{smart_parse, MediaType, ParsedMedia};
pub use quality::{QualityAttributes, QualityResolution, QualitySource};
pub use score::{
    calculate_match_score, episode_candidate_valid, is_valid_match, movie_candidate_valid,
    season_candidate_valid,
};
pub use title_match::{calculate_unified_similarity, extract_core_title, SimilarityResult};
pub use tokens::{classify_token, classify_tokens, tokenize, ClassifiedToken, TokenType};
pub use vietnamese::{detect_badges, normalize_vietnamese};
