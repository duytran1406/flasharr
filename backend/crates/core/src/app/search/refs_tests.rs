#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of the opaque download references (A-M3-5: no URL reaches the browser).

use std::time::Duration;

use super::*;
use crate::domain::locator::{Locator, SensitiveUrl};

fn file(url: &str) -> Locator {
    Locator::HostedFile {
        url: SensitiveUrl::new(url),
    }
}

#[test]
fn a_reference_resolves_to_its_locator_and_hides_it() {
    let store = DownloadRefStore::new();
    let locator = file("https://host/file/ABC?token=SECRET");
    let reference = store.store(locator.clone());
    assert_eq!(reference.len(), 32);
    assert!(reference.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(!reference.contains("SECRET"));
    assert_eq!(store.resolve(&reference), Some(locator));
}

#[test]
fn each_reference_is_different() {
    let store = DownloadRefStore::new();
    let a = store.store(file("https://host/file/A"));
    let b = store.store(file("https://host/file/B"));
    assert_ne!(a, b);
}

#[test]
fn an_unknown_or_expired_reference_resolves_to_nothing() {
    let store = DownloadRefStore::with_limits(Duration::from_millis(10), 10);
    assert_eq!(store.resolve("deadbeef"), None);
    let reference = store.store(file("https://host/file/A"));
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(store.resolve(&reference), None);
    assert_eq!(store.prune(), 1);
}

#[test]
fn the_oldest_reference_is_dropped_at_capacity() {
    let store = DownloadRefStore::with_limits(Duration::from_secs(60), 2);
    let first = store.store(file("https://host/file/A"));
    let second = store.store(file("https://host/file/B"));
    let third = store.store(file("https://host/file/C"));
    assert_eq!(store.resolve(&first), None);
    assert!(store.resolve(&second).is_some());
    assert!(store.resolve(&third).is_some());
}
