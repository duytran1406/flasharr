# 0007. Plugin registry

## Context
The legacy backend has no trait for a search source or a download client (AUDIT R27) and checks for TorBox by string inside the engine (R29). The user expects more debrid services, file hosts and search sources later, and chose a full qBittorrent manager.

## Decision
1. **A plugin** is a provider module plus a descriptor: its id, the ports it implements, a typed settings struct, which fields are secrets, and a form description for the generic settings form. Plugins are compiled in. Nothing is loaded at runtime.
2. **An instance** is one configured use of a plugin: an id, a display name, an enabled flag, its settings, its secrets. Every plugin may have several instances (decision D1: several qBittorrent servers, several Stremio add-ons, several Fshare accounts). Instances are rows in `plugin_instances`; their secrets are in `secrets`, keyed by instance and field.
3. **The registry** in `core` holds the live instances behind each port: all `SearchSource`s, all `CacheChecker`s, all `LinkResolver`s, all `DownloadClient`s, and so on. Application services ask the registry for a port, never for a plugin by name.
4. **Rebuild on change.** When an instance is created, changed, enabled, disabled or deleted, the registry rebuilds that instance only. Work in flight keeps the instance it started with until it finishes.
5. **Health.** Every instance implements `ProviderHealth`; the settings screen shows the result, and a "test" action runs it on demand, also for settings not saved yet.

## Reasons
- One mechanism for one instance or many means the single-instance case is not special.
- Asking for ports keeps provider names out of the core: the planner works with "a cache checker said yes" and "a download client that accepts torrents".
- A generic form driven by the descriptor means a new plugin needs no new settings screen.

## Consequences
- Adding a plugin touches: one new folder in `providers/`, one descriptor, one registration line in the server's wiring. The frontend needs nothing unless the plugin wants a custom screen.
- An acquisition records the id of the instance that handles each step, so a restart can find it again. If that instance was deleted, the step fails with `Unavailable` and the plan moves on.
- Endpoints: `GET /api/plugins` (descriptors), `/api/plugin-instances` (create, read, update, delete), `POST /api/plugin-instances/{id}/test` and `POST /api/plugins/{plugin}/test` for unsaved settings.

## Checked against
- Nothing external. The multi-instance model follows qui's design as summarised in AUDIT section 3; qui's code was not copied (it is GPL-2.0-or-later, Flasharr is MIT).
