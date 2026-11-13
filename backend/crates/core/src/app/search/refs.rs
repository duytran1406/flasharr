//! Opaque download references.
//!
//! A search result the browser holds may point at a URL that carries a
//! provider credential (an indexer API key in a download URL, a share token).
//! The source already replaces such a URL with a random reference
//! (`specs/torrent-debrid.md` P8-P11); this store is the search service's
//! session-scoped side of the same rule: a grab sends a candidate id, and the
//! locator is resolved here, never in the browser (`ACCEPTANCE.md` A-M3-5).
//!
//! The store is bounded both by capacity and by time, like the legacy one
//! (spec rule 2.12: 50,000 entries, 30 minutes).

use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use rand::{rngs::OsRng, RngCore};

use crate::domain::locator::Locator;

/// How long a reference keeps resolving.
pub const REF_TTL: Duration = Duration::from_secs(30 * 60);
/// How many references are kept before the oldest is dropped.
pub const REF_CAPACITY: usize = 50_000;

/// A bounded, expiring store of locators behind random references.
#[derive(Debug, Default)]
pub struct DownloadRefStore {
    inner: Mutex<Refs>,
    ttl: Duration,
    capacity: usize,
}

#[derive(Debug, Default)]
struct Refs {
    entries: HashMap<String, (Locator, Instant)>,
    order: VecDeque<String>,
}

impl DownloadRefStore {
    /// A store with the default TTL and capacity.
    pub fn new() -> Self {
        Self::with_limits(REF_TTL, REF_CAPACITY)
    }

    /// A store with explicit limits, for tests.
    pub fn with_limits(ttl: Duration, capacity: usize) -> Self {
        Self {
            inner: Mutex::new(Refs::default()),
            ttl,
            capacity: capacity.max(1),
        }
    }

    /// Hides a locator behind a new reference and returns the reference.
    pub fn store(&self, locator: Locator) -> String {
        let reference = new_reference();
        let mut refs = self.lock();
        refs.entries
            .insert(reference.clone(), (locator, Instant::now()));
        refs.order.push_back(reference.clone());
        while refs.order.len() > self.capacity {
            if let Some(oldest) = refs.order.pop_front() {
                refs.entries.remove(&oldest);
            }
        }
        reference
    }

    /// The locator of a reference, or `None` when it never existed or expired.
    pub fn resolve(&self, reference: &str) -> Option<Locator> {
        let refs = self.lock();
        let (locator, stored_at) = refs.entries.get(reference)?;
        (stored_at.elapsed() < self.ttl).then(|| locator.clone())
    }

    /// Drops every expired entry and returns how many went.
    pub fn prune(&self) -> usize {
        let mut refs = self.lock();
        let ttl = self.ttl;
        let before = refs.entries.len();
        let expired: Vec<String> = refs
            .entries
            .iter()
            .filter(|(_, (_, stored_at))| stored_at.elapsed() >= ttl)
            .map(|(reference, _)| reference.clone())
            .collect();
        for reference in &expired {
            refs.entries.remove(reference);
        }
        refs.order.retain(|reference| !expired.contains(reference));
        before - refs.entries.len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Refs> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A random 32-hex-character reference. Not a credential; only hard to guess.
fn new_reference() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
#[path = "refs_tests.rs"]
mod tests;
