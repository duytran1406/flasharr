# Acceptance scenarios

Each scenario is tagged with the milestone that must pass it. A milestone's staging check runs every scenario tagged with it and every earlier scenario that its changes could break. Results go to `RESULTS.md`.

Part A holds the baseline scenarios from the milestone table in REFACTOR_PLAN section 5. Part B holds the scenarios derived from `BUGS.md`; each names the bug it guards against.

"Staging" is `flasharr-staging` on LXC 112 (http://192.168.1.112:8585) unless a scenario says otherwise.

## Part A. Baseline

### M1. Walking skeleton

- **A-M1-1 Setup on a fresh install.** Given an empty data directory, when the user opens the app, then the setup wizard is shown, and after it finishes the user is logged in and `GET /api/health` still answers.
- **A-M1-2 Login and logout.** Given a user, when they log in with the right password they reach the home page; with a wrong password they see an error and no session cookie is set; after logout every API call answers 401.
- **A-M1-3 Every route needs a session.** Given no session, when any route outside the public list (health, login, setup while no user exists) is called, then it answers 401 with the standard error body. The router-walk test passes.
- **A-M1-4 Setup closes.** Given a user exists, when any setup route is called without a session, then it answers 401 or 404, never 200.
- **A-M1-5 Settings round trip.** Given a logged-in user, when they change a setting and reload the page, then the new value is shown, and a `settings` event reached the open page without a reload.
- **A-M1-6 Secrets stay secret.** Given a saved password or API key, when the settings are read through the API, then the response says "set" and never contains the value, and the value in the database is not plaintext.
- **A-M1-7 Realtime connection.** Given a logged-in page, then one WebSocket is open; when the server restarts, the page reconnects within 30 seconds without a reload; a WebSocket upgrade without a session or from a foreign `Origin` is refused.
- **A-M1-8 Build stamp.** `GET /api/health` on staging reports the commit that was deployed.

### M2. Fshare download

- **A-M2-1 Link to file.** Given an Fshare account, when the user pastes an Fshare file link, then an acquisition appears at once, shows progress at least once a second, and ends `Completed` with the file in the download folder at the right size.
- **A-M2-2 Restart mid-download.** Given a download at more than 10%, when the container is restarted, then the acquisition continues from where it stopped (not from zero) and completes.
- **A-M2-3 Expired link.** Given a download whose direct link expires, then the engine gets a new link and continues without user action.
- **A-M2-4 Pause, resume, cancel.** Each works from the UI, is reflected in the list within a second, and cancel removes the partial file.
- **A-M2-5 Duplicate.** Given an acquisition for a file is active, when the same link is pasted again, then the user is told it already exists and no second download starts.
- **A-M3-8 Folder link.** [moved from M2 as A-M2-6 at the M3 kickoff] Given an Fshare folder link, then the user can choose files from it and each becomes an acquisition.
- **A-M2-7 Errors are named.** Given a dead link, a wrong password, or an account without quota, then the acquisition fails with a message that says which, not a generic error.

### M3. Search

- **A-M3-1 Results arrive per source.** When the user searches a well-known movie, then each source shows its own status (searching, done with N results, failed with a reason), and the first results appear as soon as the fastest source answers, not when the slowest finishes.
- **A-M3-2 A slow source does not block.** Given one source that does not answer, then the others' results are shown and usable, and the slow one is shown as timed out with its name.
- **A-M3-3 Stable grouping and order.** Results are grouped by release; a group shown on screen does not jump to another position while more results arrive; the final order is explained by visible attributes (quality, size, source, seeders or cache state).
- **A-M3-4 Episode, season, movie.** Searching an episode shows episode results and season packs that contain it, labelled as packs; searching a season shows packs and per-episode coverage.
- **A-M3-5 Grab from search.** When the user grabs a result, then an acquisition is created and the search dialog says so; the browser never receives a download URL that contains a provider key.
- **A-M3-6 Cancel.** Closing the search dialog stops the search on the server.
- **A-M3-7 Same counts as production or better.** For five titles chosen in M3-10, staging finds at least as many usable results as production, and every difference is explained in `RESULTS.md`.

### M4. Torrent path

- **A-M4-1 Cache badge.** Torrent results show whether TorBox has them cached, and the badge appears without delaying the results.
- **A-M4-2 Cached torrent.** Grabbing a cached torrent downloads over HTTP through the engine and never adds anything to qBittorrent.
- **A-M4-3 Uncached torrent.** Grabbing an uncached torrent adds it to qBittorrent under the Flasharr category, and its progress shows in the downloads list, updated at least every few seconds.
- **A-M4-4 Fallback.** Given TorBox fails during a cached download, then the acquisition continues through qBittorrent without user action, and the list shows which step failed and why.
- **A-M4-5 Restart on either path.** Restarting the container during the TorBox step or the qBittorrent step continues the acquisition.
- **A-M4-6 Remote cleanup.** When a TorBox step is abandoned or finishes, the remote TorBox item is removed exactly once.

### M5. Sonarr and Radarr

- **A-M5-1 Indexer and client tests pass** in Sonarr and in Radarr.
- **A-M5-2 Interactive search** in Sonarr and Radarr lists releases from every enabled source, including torrents, with sensible titles.
- **A-M5-3 Automatic search, grab and import.** For the test series and the test movie, an automatic search grabs a release, Flasharr fetches it the fastest way, and Sonarr or Radarr imports it.
- **A-M5-4 Upgrade.** Given the library already has a file, when a better release is grabbed, then it is imported as an upgrade.
- **A-M5-5 Failed grab.** Given a grab whose download fails, then Sonarr or Radarr sees it as failed in history and can search again.
- **A-M5-6 Queue removal.** Removing an item from the Sonarr or Radarr queue stops the download in Flasharr.
- **A-M5-7 No interference.** Normal automation of other series and movies keeps using production during the test (tag restriction).

### M6. qBittorrent manager

- **A-M6-1 Everything listed.** The torrents page lists every torrent in qBittorrent, including ones Flasharr did not add, for every configured instance.
- **A-M6-2 Responsive with the full library.** First rows appear within 2 seconds; applying a filter or sort takes under a second; scrolling stays smooth. Measured values go to `RESULTS.md`.
- **A-M6-3 Bulk actions.** Pause, resume, delete (with and without files), recheck and set category on a selection work and are reflected without a reload.
- **A-M6-4 Live without polling.** Rows update while the page is open, and the browser makes no periodic HTTP requests for them.

### M7. Discovery and library

- **A-M7-1 Home and discover** pages load trending and filtered lists; posters load through the server.
- **A-M7-2 Detail pages** for a movie, a series and a collection show the library state from Sonarr or Radarr and offer search and request actions.
- **A-M7-3 Request.** Requesting a movie or series adds it to Radarr or Sonarr with the chosen profile.
- **A-M7-4 Calendar and library** pages list what Sonarr and Radarr have.
- **A-M7-5 Edit a title.** Given a series in Sonarr and a movie in Radarr, when the user changes the monitored flag, the quality profile and the tags from Flasharr, then the change is visible in Sonarr's and Radarr's own UI, and moving the root folder relocates the files.
- **A-M7-6 Delete a title.** Given a series with 8 episode files and a movie with one file, when the user deletes each from Flasharr twice — once keeping the files and once removing them — then the title leaves the library, the files are kept and removed respectively, and the confirmation and its outcome ("removed 8 episode files") are both shown.
- **A-M7-7 Monitor.** Given a series with a season and a movie, when the user unmonitors one season and one episode from Flasharr, then Sonarr and Radarr report them unmonitored, and a later automatic search does not grab them.
- **A-M7-8 Queue, blocklist and wanted.** Given items in the queue, the blocklist and the wanted list, when the user removes a queue item, grabs another, clears a blocklist entry and opens the wanted list from Flasharr, then Sonarr and Radarr show the same state.
- **A-M7-9 Profiles, root folders, tags and collections.** When the user adds a root folder, creates a tag, edits a quality profile and edits a Radarr collection from Flasharr, then each is present in the app's own UI; deleting a profile still in use surfaces the app's refusal as a readable message.
- **A-M7-10 Nothing destructive without confirmation.** Given every write route, when it is called without a session the answer is 401; when a delete is clicked once in the UI, nothing is deleted.
- **A-M7-5 Edit a title.** Given a series in Sonarr and a movie in Radarr, when the user changes the monitored flag, the quality profile and the tags from Flasharr, then the change is visible in Sonarr's and Radarr's own UI, and moving the root folder relocates the files.
- **A-M7-6 Delete a title.** Given a series with 8 episode files and a movie with one file, when the user deletes each from Flasharr twice — once keeping the files and once removing them — then the title leaves the library, the files are kept and removed respectively, and the confirmation and its outcome ("removed 8 episode files") are both shown.
- **A-M7-7 Monitor.** Given a series with a season and a movie, when the user unmonitors one season and one episode from Flasharr, then Sonarr and Radarr report them unmonitored, and a later automatic search does not grab them.
- **A-M7-8 Queue, blocklist and wanted.** Given items in the queue, the blocklist and the wanted list, when the user removes a queue item, grabs another, clears a blocklist entry and opens the wanted list from Flasharr, then Sonarr and Radarr show the same state.
- **A-M7-9 Profiles, root folders, tags and collections.** When the user adds a root folder, creates a tag, edits a quality profile and edits a Radarr collection from Flasharr, then each is present in the app's own UI; deleting a profile still in use surfaces the app's refusal as a readable message.
- **A-M7-10 Nothing destructive without confirmation.** Given every write route, when it is called without a session the answer is 401; when a delete is clicked once in the UI, nothing is deleted.

### M8. Cutover

- **A-M8-1 Everything above passes on one build.**
- **A-M8-2 Soak.** Staging runs at least one full day with scripted searches and small downloads; no restarts, no growing memory, no error lines without a known cause.
- **A-M8-3 Rollback works.** The rollback commands in `CUTOVER.md` were tried on staging before the cutover.

## Part B. From the bug list

Each scenario names the bug it guards against and says how it is run: `automated` (a test in the workspace, against fakes or fixtures) or `staging` (run on `flasharr-staging` during the milestone's staging check). Bugs that a Part A scenario already catches, or that share a Part B scenario with a related bug, are listed in the mapping table at the end of this part. The minor items `B-MIN-*` have no scenario.

### Search and results

- **B-SRCH-02** [M3, automated] Given one fake source that answers at once and one that never answers, when the overall deadline passes, then the first source's results are in the session, and each source reports its own state (`done` or `timed_out`).
- **B-SRCH-03** [M3, staging] Given Prowlarr enabled on staging, when five well-known titles are searched, then Prowlarr reports results for at least one of them, and every Prowlarr timeout names Prowlarr and the time waited. Record time to first Prowlarr result in `RESULTS.md`.
- **B-SRCH-04** [M3, automated] Given a fake Prowlarr with three indexers, when one search runs, then the fake receives exactly one request per lane, or one per indexer that names that indexer, never the same request twice.
- **B-SRCH-05** [M3, automated] Given metadata lookups that each take 2 s, when a search starts, then the first source request is sent within 500 ms.
- **B-SRCH-06** [M3, automated] Given TMDB failing for a title, when the same title is searched again after TMDB recovers, then the enrichment (aliases, local titles) is used.
- **B-SRCH-07** [M3, automated] Given two episode searches of the same series without a TVDB index, then Sonarr's series list is fetched at most once.
- **B-SRCH-09** [M3, automated] Given the same candidates delivered in three different arrival orders, then the final order is identical each time, and groups with equal rank keep a fixed tie-break (no hash-map order).
- **B-SRCH-11** [M3, automated] Given a single-episode torrent and an Fshare file for the same episode, then both appear in one grouped list and neither is labelled a pack.
- **B-SRCH-12** [M3, automated] Given a Stremio stream with `name` and `title` but no `behaviorHints.filename`, then the row's name comes from them and its quality, season and episode are parsed.
- **B-SRCH-13** [M3, automated] Given the same info hash from Prowlarr (no file index) and from Stremio (with a file index, and once in base32), then one group lists both sources.
- **B-SRCH-15** [M3, automated] Given a 24-episode season and fake add-ons that each take 9 s, then the season search ends within its deadline and reports the unfinished part as a timeout, not as "add-on unavailable".
- **B-SRCH-16** [M3, automated] Given more episode requests than per-add-on slots, then time spent waiting for a slot does not count against the per-request deadline.
- **B-SRCH-17** [M3, automated] Given two season packs covering the same episodes at 720p and 1080p, the 1080p pack ranks first; given one cached on TorBox, the cache state is a ranking input.
- **B-SRCH-18** [M3, automated] The release-name fixtures (legacy `utils/search_scoring_tests.rs` and the folder-cache names) are parsed by one parser; the folder identity filter and scoring read the same parse result.
- **B-SRCH-19** [M3, automated] Label regressions: a movie query containing the letters `s` and `e` keeps media type `movie`; `Movie.DVDRip` has no Dolby Vision badge; `Show.S04E01` is caught by the movie filter; `Movie.2025.1080p.x265` and archives are treated the same for every intent.
- **B-SRCH-22** [M4, automated] Given a TorBox cache result arriving after a group is shown, then the group's name, quality and position do not change; only its cache badge does.
- **B-SRCH-23** [M3, automated] Torznab XML fixtures with every XML entity and both attribute orders parse to the same candidates as their JSON equivalents.
- **B-SRCH-25** [M3, automated] Given Sonarr reports episodes 1 to 5 of a season as present, then the season search does not ask add-ons for those episodes.
- **B-SRCH-26** [M3, staging] Given three Stremio add-ons of which one is unreachable, when "refresh all" runs, then the other two are refreshed and the failing one shows a failure class (for example DNS or timeout), which is also logged.
- **B-SRCH-27** [M3, automated] Given an add-on whose manifest declares only TMDB id prefixes, then it is asked with a TMDB id or not at all, never with an IMDb id.

### Sonarr/Radarr emulation

- **B-EMU-02** [M5, staging] Given the test series and test movie, when Sonarr and Radarr run an automatic search, then each search returns at least one result that production's sources also have. Record the result counts of 20 searches in `RESULTS.md`; zero-result searches must each have an explanation.
- **B-EMU-03** [M5, automated] Golden test: a `tvsearch` with only `tvdbid`, `season` and `ep` returns items whose titles start with the series name and contain `SxxEyy`; a season pack's title contains the series name and `Sxx`, never `Unknown`.
- **B-EMU-04** [M5, automated] Given a TorBox-cached torrent candidate, then its item is a torrent item whose grab reference resolves to that candidate, never an Fshare item.
- **B-EMU-05** [M5, automated] Every item returned by `t=search`, `t=tvsearch` and `t=movie` links to the grab endpoint, never to a provider's web page.
- **B-EMU-06** [M5, automated] `tvsearch` with no season returns items for any season of the series; an empty `q` returns an empty valid feed; the word `phim` is never searched.
- **B-EMU-07** [M5, automated] `cat=5040` returns only TV HD items; `offset=100&limit=100` returns the second page and the response's `offset` and `total` are correct.
- **B-EMU-08** [M5, automated] A candidate with no detected resolution is emitted without one; `[Group] Movie [1080p]` and `Show 1920x1080` are not categorised as anime or TV; no `-FShare` tag on torrent items.
- **B-EMU-09** [M5, automated] Given a configured public URL `https://flasharr.example`, every link in a Newznab response starts with it.
- **B-EMU-10** [M5, automated] A search authenticated by the `X-Api-Key` header answers 200; by a wrong key 401 with Newznab error XML.
- **B-EMU-11** [M5, automated] Golden error documents: missing `t`, unknown function, wrong key and an `addfile` failure each answer the protocol's error document with its documented code, and messages are XML-escaped.
- **B-EMU-12** [M5, automated] A paused acquisition appears in the SABnzbd `queue` with status `Paused`.
- **B-EMU-13** [M5, automated] Given a batch where one item failed and one completed, then `history` shows both, the failed one with its message.
- **B-EMU-14** [M5, automated] `pause`, `resume` and `delete` with an unknown `nzo_id` answer `{"status": false}`; `delete` of a running item stops the transfer and removes it from queue and history.
- **B-EMU-15** [M5, automated] Given a non-default download path in configuration, `get_config` and `history` report paths under it, and no item is hidden because of its path prefix.
- **B-EMU-16** [M5, automated] `addurl` with a URL that is not a supported reference answers an error and queues nothing.
- **B-EMU-17** [M5, automated] `history` honours `start` and `limit`; failed items older than the retention setting are not returned.
- **B-EMU-18** [M5, automated] A history slot's `name` equals the release title that was grabbed, for a movie, an episode and a season pack; `storage` always means the same thing.
- **B-EMU-19** [M5, staging] Given a torrent that TorBox has cached, when Sonarr grabs it through Flasharr, then it is fetched over HTTP through TorBox and nothing is added to qBittorrent.
- **B-EMU-20** [M5, automated] A torrent grabbed through `addfile` reaches the download client with the trackers of the original candidate.
- **B-EMU-21** [M5, automated] While an acquisition moves from downloading to completed, every `queue` and `history` read shows it in exactly one of the two.
- **B-EMU-22** [M5, automated] Given TMDB that never answers, the indexer still answers within its deadline.
- **B-EMU-23** [M5, automated] A fake NZB built for a reference containing `&` and `<` is well-formed XML and decodes to the same reference.

### Acquisition and engine

- **B-ACQ-03** [M2, automated and staging] Given an acquisition waiting for a retry, when the server restarts, then it is waiting again and later resumes; it is never marked failed by the restart.
- **B-ACQ-05** [M2, automated] Given three workers and three finished downloads whose imports are pending, when a fourth download is queued, then it starts within 5 seconds.
- **B-ACQ-06** [M2, automated] Given placement fails, then the acquisition shows the placement step as failed with the reason, is not `Completed`, and the step can be retried alone.
- **B-ACQ-07** [M2, automated] The transition table test: every pair of state and event either has a defined next state or is rejected; `Completed → Importing` is rejected.
- **B-ACQ-08** [M2, automated] Given a worker and a user action changing the same acquisition at the same time, then exactly one change wins by compare-and-set and the other is retried or reported; a pause during start ends `Paused`.
- **B-ACQ-09** [M2, automated] Given an acquisition failed 10 minutes ago, when the user retries it, then it is queued again.
- **B-ACQ-10** [M2, automated] During a download the store shows `Downloading` and progress no older than the flush interval.
- **B-ACQ-11** [M2, automated] Given concurrency lowered from 3 to 1 and raised to 2, then at most 2 downloads run.
- **B-ACQ-12** [M2, automated] Engine against a local test server: a stream that ends early, and a `416` for a partial file of the wrong size, never end as complete.
- **B-ACQ-13** [M2, automated] Given a server that stops sending mid-file, the engine retries with `Range` within the idle timeout.
- **B-ACQ-14** [M2, automated] Given an unwritable destination, the acquisition fails with an error naming the folder, and no file is written elsewhere.
- **B-ACQ-15** [M2, automated] Classifier tests: each provider's errors map to typed classes; a message containing "resolve" is not a DNS error unless it is one; progress resets the retry count.
- **B-ACQ-16** [M2, automated] Given the link resolver fails twice with a transient error and then succeeds, the acquisition completes.
- **B-ACQ-17** [M2, automated] Given a running download, when it is deleted or downloaded again, then the old transfer stops before anything is removed, and a file in the library is never deleted.
- **B-ACQ-18** [M2, automated] A stored acquisition with an unknown state is reported at start and not restarted.
- **B-ACQ-20** [M5, staging] Given a movie already in Radarr with a file, when the user grabs it from the Flasharr UI, then a warning is shown that can be overridden; a grab from Radarr itself is never blocked.
- **B-ACQ-21** [M2, automated] CI: clippy with `expect_used`, `unwrap_used` and `panic` denied passes on the workspace.

### Placement and import

- **B-IMP-02** [M4, automated] Given placement of a torrent fails once and then succeeds, the acquisition retries placement and reaches import.
- **B-IMP-03** [M5, automated] Given Sonarr answers 500 to a lookup, nothing is added; given a lookup with no exact TVDB match, nothing is added; a TV item without a season is rejected before any add; adds use the configured profile and root.
- **B-IMP-04** [M2, automated and staging] Given a non-default layout (download base and library roots set in configuration), placement and mapping use it, and no path in the code base starts with `/data/`.
- **B-IMP-05** [M2, automated] A title containing `/` produces one folder level, not two.
- **B-IMP-06** [M2, automated] When a better file name arrives, the folder keeps the year chosen at creation.
- **B-IMP-07** [M2, automated] The media type of an acquisition comes from its request, not from its category text.
- **B-IMP-08** [M5, automated] Placing five files of one season sends one rescan; a failed rescan has the same outcome on the engine and torrent paths.
- **B-IMP-09** [M5, automated] Given an episode that already had a file, confirmation does not succeed until this download's import is seen; a TV item without an episode number is confirmed or failed, never left to time out silently.
- **B-IMP-10** [M5, automated] Given Sonarr accepts the connection and never answers, every call ends within its timeout and no download slot is held.
- **B-IMP-11** [M2, automated] Content check fixtures: a text file starting with `G`, an HTML page and a JSON error are rejected; MKV, MP4, AVI and TS samples are accepted.
- **B-IMP-12** [M2, automated] A season pack with one unlabelled extra video places every episode and reports the extra file as skipped.
- **B-IMP-14** [M5, automated] A backfill scan is recorded, and the same acquisition is not selected by the next backfill.
- **B-IMP-15** [M4, automated] A multi-file torrent is placed file by file from its content directory.
- **B-IMP-16** [M5, automated] Given an importing acquisition without a Sonarr/Radarr id after a restart, it either finds the id or fails with that reason; it never stays importing.
- **B-IMP-17** [M4, automated] Given a torrent removed from qBittorrent after its files were placed, the acquisition is not failed; the removal is recorded.

### Torrent, TorBox and qBittorrent

- **B-TOR-01** [M4, staging] Given a cached torrent and an invalid TorBox key, when the user grabs it from the search screen, then the acquisition continues through qBittorrent and the downloads list says TorBox failed and why.
- **B-TOR-02** [M4, automated] Given TorBox makes a cached torrent ready after 20 s, the grab succeeds; the readiness wait is its own setting.
- **B-TOR-03** [M4, automated] Given a Prowlarr candidate whose release title differs from every TorBox file path, the right file is selected by path from the torrent's metadata or by episode pattern; a file index alone never decides.
- **B-TOR-05** [M4, staging] A season pack cached on TorBox is grabbed through TorBox, and every episode file is downloaded.
- **B-TOR-06** [M4, automated] Reading an acquisition makes no request to any provider.
- **B-TOR-07** [M4, automated] Given TorBox takes 10 s per call, the grab request answers within 1 s with the new acquisition.
- **B-TOR-09** [M4, automated] Every TorBox call, including renewal after a restart, ends within its timeout against a server that never answers.
- **B-TOR-10** [M4, automated] A cache check of 1,000 hashes is sent in batches of the documented size.
- **B-TOR-11** [M4, automated] The TorBox base URL has one setting with one default, used by every call.
- **B-TOR-12** [M4, automated] A `.torrent` URL without a known hash: the hash is read from the downloaded metainfo before adding; if the add fails, no torrent is left in qBittorrent.
- **B-TOR-13** [M4, automated] Every torrent Flasharr adds carries the Flasharr tag and category.
- **B-TOR-14** [M4, automated] Given qBittorrent answers 500 to `torrents/info`, the caller gets an error, not "absent".
- **B-TOR-15** [M4, automated] Given two instances, one never answering, the other's changes still arrive every interval.
- **B-TOR-16** [M4, automated] A steady-state poll makes one `sync/maindata` request; version endpoints are called on connect only.
- **B-TOR-17** [M4, automated] qBittorrent is configured only through plugin instances; no settings key holds a second copy.
- **B-TOR-18** [M4, staging] Over the soak, transient qBittorrent connection drops are retried without user-visible errors, and a drop longer than one minute shows the instance as unhealthy. Record the drop count in `RESULTS.md`.

### Fshare

- **B-FSH-01** [M3, automated] Given a full sync in which one source fails, that source's items are still searchable afterwards.
- **B-FSH-02** [M3, staging] After a sync on staging, the sync report lists every failing source with its error, and the duration is recorded in `RESULTS.md`.
- **B-FSH-03** [M3, automated and staging] A folder item parsed as a movie is mapped with media type `movie` and its year, and the mapping is checked against the title; on staging, a movie search returns Fshare results for a title present in the folder cache.
- **B-FSH-04** [M2, automated] Given a saved session for account A, when account A is replaced by account B, then no request uses A's session or cookies.
- **B-FSH-06** [M2, automated] The setup screen's credential test uses the same login code as downloads.
- **B-FSH-07** [M2, automated] One failed login attempt increases the back-off counter by one.
- **B-FSH-09** [M2, automated] The Fshare app key is read from the plugin settings, with today's value as the default.
- **B-FSH-10** [M2, automated] A web login whose profile check fails is reported as failed.
- **B-FSH-11** [M2, staging] The account screen shows the real VIP expiry and quota from Fshare.
- **B-FSH-12** [M2, automated] Link parser fixtures: file and folder links with and without `des` or `token` are accepted or rejected by one parser, the same at paste time and at queue time.
- **B-FSH-13** [M3, automated] While one folder is backing off, other folders keep being crawled.
- **B-FSH-14** [M3, automated] A folder page that is an HTML error with status 200 fails that folder and keeps its items.
- **B-FSH-15** [M3, automated] Given a change on page 2 of a folder and an item deleted from another folder, the next "changed only" sync picks up both.
- **B-FSH-16** [M3, automated] After a crash during a sync, the status reads idle (or failed) at the next start, not "syncing".
- **B-FSH-17** [M3, automated] After a failed sync and a restart, the stored sync errors name the failing sources.
- **B-FSH-18** [M3, automated] Fshare query and name fixtures: episode variants keep the season; a release group containing `E` and digits does not make an episode ambiguous.
- **B-FSH-20** [M2, automated] Every Fshare request ends within its own timeout against a server that never answers.

### Realtime and UI

- **B-RT-01** [M1, automated] Given 100 changes to one topic within one tick, the socket receives one frame carrying them; a socket that did not subscribe to a topic receives nothing for it.
- **B-RT-02** [M1, automated] Given a subscriber whose queue overflows, it receives `resync` for that topic and, after reloading, matches the server state.
- **B-RT-03** [M1, automated] One state change produces exactly one event on the socket.
- **B-RT-04** [M2, automated and staging] Deleting an acquisition removes it from every open downloads list without a reload.
- **B-RT-05** [M2, automated] With five sockets open, engine statistics are computed once per interval, not once per socket.
- **B-RT-06** [M6, automated] An instance added while a page is open appears on that page with its name.
- **B-RT-07** [M1, automated] The frontend socket client logs nothing in production builds by default.
- **B-RT-08** [M1, automated] Given the server is down for one hour, the client keeps reconnecting with capped back-off and resubscribes when it is back.
- **B-RT-09** [M1, automated] Focusing the window or switching tabs sends no HTTP request while the socket is connected.
- **B-RT-10** [M1, automated] Provider health checks run on the server on their own schedule and reach the browser as events; the browser never triggers a live check by polling.
- **B-RT-11** [M2, automated] Adding a batch of 10 acquisitions makes no extra list request; the store is updated from events.
- **B-RT-12** [M2, automated] After a 10-second stall, the reported speed drops to near zero within 3 seconds.
- **B-RT-13** [M2, automated] Progress values for one acquisition, as received by a subscriber, never decrease.
- **B-RT-14** [M1, automated] `GET /api/unknown` answers 404 with the standard JSON error body.
- **B-RT-15** [M5, automated] The integration URLs shown in settings are built from the configured public URL.

### Settings, auth and security

- **B-SEC-02** [M1, automated] No route returns the indexer API key after it was created; setup routes answer 401 or 404 once a user exists.
- **B-SEC-04** [M1, automated] After every settings and account operation, a scan of the data directory finds no secret value outside the encrypted store.
- **B-SEC-05** [M4, automated] Given a transport error on a TorBox call whose URL carries the key, neither the API error nor the stored acquisition error contains the key.
- **B-SEC-06** [M3, automated] No stored acquisition, no candidate sent to the browser and no request to qBittorrent contains a Prowlarr API key.
- **B-SEC-07** [M2, automated] Log capture during every Fshare login path contains no cookie or session value.
- **B-SEC-08** [M1, automated] Eight failed logins from one address throttle that address only; a changing `X-Forwarded-For` from an untrusted peer is ignored.
- **B-SEC-09** [M1, automated] The API key comparison is constant-time, and the query-parameter form is accepted only on the emulation routes.
- **B-SEC-10** [M1, automated] By default, a cross-origin request with credentials is refused; allowed origins come from configuration.
- **B-SEC-11** [M2, automated] A connection test to a URL that redirects does not send the API key to the redirect target.
- **B-SEC-12** [M3, automated] The URL guard refuses `198.18.0.1`, `240.0.0.1`, `64:ff9b::a00:1` and `2002:a00:1::`, and the folder-list fetch goes through it.
- **B-SEC-13** [M2, staging] Change the download directory and concurrency in settings, restart the container, and the new values are in effect.
- **B-SEC-14** [M1, automated] Every documented environment variable, including the port, the data directory and nested settings, takes effect; the data directory has one default.
- **B-SEC-15** [M3, automated] The TMDB key has one source of truth; settings report where it came from correctly.
- **B-SEC-17** [M5, automated] A Sonarr URL with a base path (`/sonarr`) passes the connection test; test and save resolve a masked key the same way.
- **B-SEC-18** [M1, automated] A setup completion with one invalid integration writes nothing and answers an error naming it; a database failure is reported as a failure.
- **B-SEC-21** [M2, automated] Concurrency 0 and negative values are rejected with a validation error.

### Other

- **B-OTH-01** [M1, automated and staging] The health response lists every configured plugin instance with a real check result; stopping a fake instance makes it unhealthy within one check interval.

### Bug to covering scenario

| Bug | Covered by |
|---|---|
| B-SRCH-01 | A-M3-1 |
| B-SRCH-08 | A-M4-1 |
| B-SRCH-10 | A-M3-4 |
| B-SRCH-14 | B-SRCH-13 |
| B-SRCH-20, B-SRCH-21, B-SRCH-24 | B-SRCH-19 |
| B-EMU-01 | A-M5-2 |
| B-ACQ-01 | A-M2-4 |
| B-ACQ-02 | A-M2-3 |
| B-ACQ-04 | A-M4-5 |
| B-ACQ-19 | A-M2-4 |
| B-IMP-01 | A-M5-4 |
| B-IMP-13 | B-IMP-03 |
| B-TOR-04 | B-TOR-03 |
| B-TOR-08 | A-M4-6 |
| B-FSH-05, B-FSH-08 | A-M2-7 |
| B-FSH-19 | B-FSH-18 |
| B-SEC-01 | A-M1-3 |
| B-SEC-03 | A-M1-6 |
| B-SEC-16 | A-M1-5 |
| B-SEC-19 | A-M1-1 |
| B-SEC-20 | B-SEC-14 |
| B-OTH-02 | A-M1-3 |
| B-OTH-03 | A-M1-8 |
