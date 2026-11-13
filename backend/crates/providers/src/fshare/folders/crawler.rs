//! The Fshare folder crawler (task M3-4 part B).
//!
//! Walks a configured folder source breadth-first to depth 5, pages of 50,
//! at most 200 pages per folder, with retries and back-off (`specs/fshare.md`
//! rules 37 and 38). Concurrency is bounded by a semaphore held only for the
//! request, never across the back-off sleep (FIX of rule 38's suspected bug).
//! The semaphore is not part of the public type: tests spawn requests against
//! a local fake server.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Duration,
};

use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, SensitiveUrl},
    },
    ports::catalog::CatalogItem,
};

use super::{
    client::FolderClient,
    model::{FolderApiItem, FolderSnapshot, FolderSource},
};

/// Maximum recursion depth (rule 37).
pub const MAX_DEPTH: u32 = 5;
/// Items per page (rule 37).
pub const PER_PAGE: u32 = 50;
/// At most this many pages per folder (rule 37).
pub const MAX_PAGES_PER_FOLDER: u32 = 200;
/// Pause between pages of one folder (rule 37).
pub const PAGE_PAUSE: Duration = Duration::from_millis(100);
/// How many sources crawl at once (rule 37).
pub const SOURCE_CONCURRENCY: usize = 10;
/// How many HTTP requests are in flight across the crawl (rule 37).
pub const REQUEST_CONCURRENCY: usize = 12;

/// The result of crawling one source.
#[derive(Debug, Default)]
pub struct CrawlOutcome {
    pub items: Vec<CatalogItem>,
    /// The new snapshot of every folder the crawl touched, for the next
    /// incremental crawl (rule 43).
    pub folders: FolderSnapshots,
    pub folders_scanned: usize,
    pub folders_skipped: usize,
    pub errors: Vec<String>,
    /// True when any request failed; the caller must then keep the previous
    /// items (rule 41, FIX).
    pub failed: bool,
}

/// Builds the catalog item of one Fshare file or folder. The media columns are
/// written by the store from the parsed name (rule 46 FIX: media type and year
/// come from the name, not the source category).
pub(super) fn catalog_item(source_id: &SourceId, api: &FolderApiItem) -> CatalogItem {
    let is_folder = api.is_folder();
    let path_segment = if is_folder { "folder" } else { "file" };
    let url = format!("https://www.fshare.vn/{path_segment}/{}", api.linkcode);
    CatalogItem {
        source_id: source_id.clone(),
        source_item_id: api.linkcode.clone(),
        name: api.name.clone(),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(url),
        },
        size_bytes: Some(api.size),
        is_folder,
    }
}

/// One queued folder of the BFS, with its depth.
#[derive(Debug, Clone)]
struct QueueEntry {
    source: FolderSource,
    depth: u32,
    /// The folder this one was found in; `None` for the source root.
    parent: Option<String>,
}

/// What the previous crawl left behind, per folder code.
pub type FolderSnapshots = HashMap<String, FolderSnapshot>;

/// Crawls one source breadth-first (rule 37).
///
/// `snapshots`: folder code → what the previous crawl saw there. A folder
/// whose page-1 `modified` is unchanged and that had a single page is
/// skipped, and its files are kept through the snapshot's item ids (rule 43
/// FIX: the legacy code compared page 1 only and re-added every retained item
/// of the source at the first unchanged folder, so deletions in other folders
/// survived).
///
/// The returned `folders` map is what the caller stores as the new snapshot.
pub async fn crawl_source(
    client: &FolderClient,
    source: &FolderSource,
    source_id: &SourceId,
    snapshots: &FolderSnapshots,
    incremental: bool,
) -> CrawlOutcome {
    let mut outcome = CrawlOutcome::default();
    let mut queue = VecDeque::from([QueueEntry {
        source: source.clone(),
        depth: 0,
        parent: None,
    }]);
    let mut state = CrawlState {
        seen_folders: HashSet::new(),
        seen_files: HashSet::new(),
        items: Vec::new(),
        folders: HashMap::new(),
    };

    while let Some(entry) = queue.pop_front() {
        if !entry.source.is_folder {
            match client.fetch_file(&entry.source.code).await {
                Ok(api) => {
                    if !api.linkcode.is_empty() && state.seen_files.insert(api.linkcode.clone()) {
                        state.items.push(catalog_item(source_id, &api));
                    }
                }
                Err(error) => {
                    outcome.errors.push(format!(
                        "source '{}': file information failed: {}",
                        entry.source.label, error
                    ));
                    outcome.failed = true;
                }
            }
            continue;
        }

        // Folder BFS. The depth cap applies to queued subfolders (rule 37, E8).
        if entry.depth > MAX_DEPTH {
            outcome.errors.push(format!(
                "depth safety cap {MAX_DEPTH} reached at folder {}",
                entry.source.code
            ));
            continue;
        }
        if !state.seen_folders.insert(entry.source.code.clone()) {
            continue;
        }
        outcome.folders_scanned += 1;
        let ctx = CrawlContext {
            client,
            source_id,
            snapshots,
            incremental,
        };
        crawl_folder_pages(&ctx, &entry, &mut outcome, &mut queue, &mut state).await;
    }
    outcome.items = state.items;
    outcome.folders = state.folders;
    outcome
}

/// The shared state of one crawl: the folders already seen, the files already
/// collected, the items found so far and the new folder snapshots.
struct CrawlState {
    seen_folders: HashSet<String>,
    seen_files: HashSet<String>,
    items: Vec<CatalogItem>,
    folders: FolderSnapshots,
}

/// What one crawl passes down to its page walker.
struct CrawlContext<'a> {
    client: &'a FolderClient,
    source_id: &'a SourceId,
    snapshots: &'a FolderSnapshots,
    incremental: bool,
}

/// Pages through one folder and appends items and subfolders. Split out to keep
/// [`crawl_source`] under the function-line limit.
async fn crawl_folder_pages(
    ctx: &CrawlContext<'_>,
    entry: &QueueEntry,
    outcome: &mut CrawlOutcome,
    queue: &mut VecDeque<QueueEntry>,
    state: &mut CrawlState,
) {
    let page_walk = walk_pages(ctx.client, entry, ctx.source_id, state).await;
    match page_walk {
        PageWalk::Failed(error) => {
            outcome.errors.push(error);
            outcome.failed = true;
        }
        PageWalk::Empty => {
            // B-FSH-14: a page that parses to zero items, for example an HTML
            // error page with status 200, fails the folder.
            outcome.errors.push(format!(
                "source '{}': folder {} returned a page with no items",
                entry.source.label, entry.source.code
            ));
            outcome.failed = true;
        }
        PageWalk::Done(walk) => {
            finish_folder(ctx, entry, outcome, queue, state, walk).await;
        }
    }
}

/// One page loop's outcome.
enum PageWalk {
    /// A request failed; the message names the folder.
    Failed(String),
    /// A page parsed to zero items (B-FSH-14).
    Empty,
    /// The walk ended: its aggregate and the subfolders it found.
    Done(Walk),
}

/// What one folder's page walk collected.
struct Walk {
    modified: i64,
    pages: u32,
    item_ids: Vec<String>,
    subfolders: Vec<FolderApiItem>,
}

/// Requests every page of one folder, pausing between pages (rule 37). The
/// state's `seen_files` deduplicates across folders; items are added to
/// `state.items` as pages arrive.
async fn walk_pages(
    client: &FolderClient,
    entry: &QueueEntry,
    source_id: &SourceId,
    state: &mut CrawlState,
) -> PageWalk {
    let mut page: u32 = 1;
    let mut page1_modified: Option<i64> = None;
    let mut item_ids: Vec<String> = Vec::new();
    let mut subfolders: Vec<FolderApiItem> = Vec::new();
    loop {
        let fetched = client
            .fetch_page(&entry.source.code, entry.source.token.as_deref(), page)
            .await;
        let (items, has_next) = match fetched {
            Ok(pair) => pair,
            Err(error) => {
                return PageWalk::Failed(format!(
                    "source '{}': folder {} failed: {}",
                    entry.source.label, entry.source.code, error
                ));
            }
        };
        if page == 1 {
            page1_modified = items.iter().filter_map(|i| i.modified).max();
        }
        // B-FSH-14: a page that parses to zero items, for example an HTML
        // error page with status 200, fails the folder.
        if items.is_empty() {
            return PageWalk::Empty;
        }
        collect_items(&items, source_id, state, &mut item_ids, &mut subfolders);
        // `_links.next` is the only end signal (X10): a page can be shorter
        // than `per-page` and still be followed by another. A server that
        // always sends `next` is bounded by the page limit below.
        if !has_next {
            break;
        }
        page += 1;
        if page > MAX_PAGES_PER_FOLDER {
            tracing::warn!(code = %entry.source.code, "hit the page limit for a folder");
            break;
        }
        tokio::time::sleep(PAGE_PAUSE).await;
    }
    // The loop only exits after a page was served, so `page` is the count.
    PageWalk::Done(Walk {
        modified: page1_modified.unwrap_or_default(),
        pages: page,
        item_ids,
        subfolders,
    })
}

/// Splits one page into its files and subfolders.
fn collect_items(
    items: &[FolderApiItem],
    source_id: &SourceId,
    state: &mut CrawlState,
    item_ids: &mut Vec<String>,
    subfolders: &mut Vec<FolderApiItem>,
) {
    for api in items {
        if api.is_folder() {
            if !api.linkcode.is_empty() {
                subfolders.push(api.clone());
            }
        } else if !api.linkcode.is_empty() && state.seen_files.insert(api.linkcode.clone()) {
            item_ids.push(api.linkcode.clone());
            state.items.push(catalog_item(source_id, api));
        }
    }
}

/// Applies one finished page walk: the incremental skip (rule 43), the new
/// snapshot and the subfolders of the BFS.
async fn finish_folder(
    ctx: &CrawlContext<'_>,
    entry: &QueueEntry,
    outcome: &mut CrawlOutcome,
    queue: &mut VecDeque<QueueEntry>,
    state: &mut CrawlState,
    walk: Walk,
) {
    let CrawlContext {
        client: _,
        source_id: _,
        snapshots,
        incremental,
    } = *ctx;
    // The incremental skip (rule 43): a folder whose page-1 `modified` is
    // unchanged and that had a single page keeps its items. Only a
    // single-page folder can be skipped: a change on page 2 would go unseen
    // if the folder were compared by page 1 alone.
    if incremental {
        if let Some(snapshot) = snapshots.get(&entry.source.code) {
            if snapshot.is_unchanged(walk.modified, walk.pages) {
                outcome.folders_skipped += 1;
                tracing::debug!(code = %entry.source.code, "skipped an unchanged folder");
                // The folder's files stay in the index; the items of this
                // crawl are not re-added, and the deletions of other folders
                // are not masked (rule 43 FIX). The subfolders of a skipped
                // folder are not queued either: the subtree is unchanged.
                state.folders.insert(
                    entry.source.code.clone(),
                    FolderSnapshot {
                        modified: walk.modified,
                        pages: walk.pages,
                        item_ids: snapshot.item_ids.clone(),
                        parent: entry.parent.clone(),
                    },
                );
                return;
            }
        }
    }

    // The folder changed: its files are the ones just seen. A file that
    // disappeared from the folder is not in `item_ids` and is dropped by the
    // caller's `remove_missing`.
    state.folders.insert(
        entry.source.code.clone(),
        FolderSnapshot {
            modified: walk.modified,
            pages: walk.pages,
            item_ids: walk.item_ids.clone(),
            parent: entry.parent.clone(),
        },
    );
    for api in walk.subfolders {
        queue.push_back(QueueEntry {
            source: FolderSource {
                code: api.linkcode.clone(),
                is_folder: true,
                label: entry.source.label.clone(),
                token: entry.source.token.clone(),
                url: format!("https://www.fshare.vn/folder/{}", api.linkcode),
            },
            depth: entry.depth + 1,
            parent: Some(entry.source.code.clone()),
        });
    }
}

#[cfg(test)]
#[path = "crawler_tests.rs"]
mod tests;
