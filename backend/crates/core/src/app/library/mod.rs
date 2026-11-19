//! Library: what *arr holds and what Flasharr is doing to fill it.

pub mod service;

#[cfg(test)]
mod service_tests;

pub use service::{
    LibraryParts, LibraryRow, LibraryService, ListKind, ListQuery, ListSort, SortDir,
    StatusFilter,
};
