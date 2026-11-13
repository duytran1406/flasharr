//! Compiling the constant regex patterns the release parsers use.
//!
//! Every pattern in this module is a literal written in the source. A pattern
//! that fails to compile is a programming error, so the fallback is a pattern
//! that matches nothing: a broken pattern must never make the parser match
//! everything.

use regex::Regex;

/// Compiles a constant pattern, falling back to a never-matching regex.
///
/// The fallback is `[^\s\S]` — a character class that is neither whitespace
/// nor non-whitespace, so it can never match at any position. A broken
/// pattern must never make the parser match everything.
pub fn build(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(_) => fallback(),
    }
}

/// The never-matching fallback.
fn fallback() -> Regex {
    // "[^\s\S]" always compiles; the second arm cannot be reached, but keeps
    // the function total without panicking.
    match Regex::new(r"[^\s\S]") {
        Ok(regex) => regex,
        Err(_) => Regex::new("$").unwrap_or_else(|_| {
            // The last resort: an empty regex, which also always compiles.
            // Reaching this means the regex crate is broken.
            Regex::new("").unwrap_or_else(|_| {
                #[allow(clippy::panic)]
                {
                    panic!("the regex crate cannot compile an empty pattern")
                }
            })
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_pattern_compiles() {
        let regex = build(r"(?i)^S(\d{1,2})E(\d{1,4})$");
        assert!(regex.is_match("S01E02"));
        assert!(!regex.is_match("S01"));
    }

    #[test]
    fn an_invalid_pattern_falls_back_to_something_that_never_matches_a_token() {
        // Look-around is not supported by the regex crate.
        let regex = build(r"(?<=a)b");
        assert!(!regex.is_match("ab"));
        assert!(!regex.is_match("b"));
    }
}
