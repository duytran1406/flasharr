//! Helpers every provider uses. A provider module may import from here, never
//! from another provider (ARCHITECTURE section 2).

pub mod circuit_breaker;
pub mod host_pool;
pub mod http;
pub mod net_guard;

#[cfg(test)]
mod net_guard_tests;

/// Only rank aliases by script after exhausting explicitly English names.
pub(crate) fn fallback_title<'a>(primary: &'a str, aliases: &'a [String]) -> &'a str {
    let primary = primary.trim();
    let latin = |s: &&str| {
        s.chars().any(char::is_alphabetic)
            && s.chars()
                .filter(|c| c.is_alphabetic())
                .all(|c| c.is_ascii_alphabetic() || matches!(c, 'À'..='ɏ' | 'Ḁ'..='ỿ'))
    };
    let names = aliases.iter().map(|s| s.trim()).filter(|s| !s.is_empty());
    std::iter::once(primary)
        .chain(names.clone())
        .find(latin)
        .or_else(|| names.into_iter().find(|s| *s != primary))
        .unwrap_or(primary)
}
