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
- **A-M2-6 Folder link.** Given an Fshare folder link, then the user can choose files from it and each becomes an acquisition.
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

### M8. Cutover

- **A-M8-1 Everything above passes on one build.**
- **A-M8-2 Soak.** Staging runs at least one full day with scripted searches and small downloads; no restarts, no growing memory, no error lines without a known cause.
- **A-M8-3 Rollback works.** The rollback commands in `CUTOVER.md` were tried on staging before the cutover.

## Part B. From the bug list

Added in task M0-8 once `BUGS.md` exists.
