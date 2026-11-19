<script lang="ts">
  import { goto } from "$app/navigation";
  import { fetchLibraryOverview } from "$lib/stores/arr";
  import { downloadStore, onDownloadEvent } from "$lib/stores/downloads.svelte";
  import { mediaIdentityHref, resolveMediaIdentity } from "$lib/utils/mediaIdentity";
  import MediaCardGrid from "./MediaCardGrid.svelte";
  import MediaCardList from "./MediaCardList.svelte";
  import MediaCardBanner from "./MediaCardBanner.svelte";
  import { resolveStatusColor, type MediaCardProps } from "./media-card.types";

  let {
    item,
    viewMode = "grid",
    showProgressBar = true,
    showStatusBar = true,
    showBadges = true,
    showActions = true,
    badge,
    statusType: statusTypeProp = null,
    statusLabel: statusLabelProp = null,
    hideDetailsButton = true,
    onclick,
  }: MediaCardProps = $props();

  // --- Derived identity and link -----------------------------------------
  const isSeries = $derived(item.mediaType === "tv");

  const linkHref = $derived.by(() => {
    if (item.href) return item.href;
    const identity = resolveMediaIdentity({
      ...item,
      type: isSeries ? "tv" : "movie",
    });
    return mediaIdentityHref(identity) ?? `/${isSeries ? "tv" : "movie"}/${item.id}`;
  });

  // --- Library-derived metrics -------------------------------------------
  const epCount = $derived(item.episodeCount ?? 0);
  const epFileCount = $derived(item.episodeFileCount ?? 0);
  const missing = $derived(isSeries ? Math.max(0, epCount - epFileCount) : item.hasFile === false ? 1 : 0);
  const progress = $derived(isSeries && epCount > 0 ? Math.round((epFileCount / epCount) * 100) : 0);

  // --- Live download tracking --------------------------------------------
  let isDownloading = $state(false);
  let liveStatusType = $state<string | null>(null);
  let liveStatusLabel = $state<string | null>(null);

  const resolvedStatusType = $derived(statusTypeProp ?? liveStatusType ?? libraryStatusType());
  const resolvedStatusLabel = $derived(statusLabelProp ?? liveStatusLabel ?? libraryStatusLabel());
  const statusColor = $derived(resolveStatusColor(resolvedStatusType));

  const showTopStatusBar = $derived(showStatusBar && !isSeries && resolvedStatusType != null);
  const showTopProgress = $derived(showStatusBar && showProgressBar && isSeries && epCount > 0);
  const showScrimProgress = $derived(!showStatusBar && showProgressBar && isSeries && epCount > 0);

  function libraryStatusType(): string | null {
    if (isDownloading) return "purple";
    const hasLibraryData = item.monitored !== undefined || item.hasFile !== undefined;
    if (!hasLibraryData) return null;

    if (!isSeries) {
      if (item.hasFile === true && item.monitored === true) return "green";
      if (item.hasFile !== true && item.monitored === true) return "red";
      return "yellow";
    }
    const monitored = item.monitored === true;
    const complete = epCount > 0 && epFileCount >= epCount;
    const status = String(item.seriesStatus || "").toLowerCase();
    if (monitored && epCount > 0 && epFileCount < epCount) return "red";
    if (status.includes("continuing") && complete) return "green";
    if (status.includes("upcoming")) return "yellow";
    if (status.includes("ended")) return "green";
    if (status.includes("continuing")) return "yellow";
    return "yellow";
  }

  function libraryStatusLabel(): string | null {
    if (isDownloading) return "DOWNLOADING";
    const hasLibraryData = item.monitored !== undefined || item.hasFile !== undefined;
    if (!hasLibraryData) return null;

    if (!isSeries) {
      if (item.hasFile === true && item.monitored === true) return "DOWNLOADED · MONITORED";
      if (item.hasFile !== true && item.monitored === true) return "MISSING · MONITORED";
      return "MISSING · UNMONITORED";
    }
    const monitored = item.monitored === true;
    const complete = epCount > 0 && epFileCount >= epCount;
    const status = String(item.seriesStatus || "").toLowerCase();
    if (monitored && epCount > 0 && epFileCount < epCount) return "MONITORED · INCOMPLETE";
    if (status.includes("continuing") && complete) return "CONTINUING · FULLY CAUGHT UP";
    if (status.includes("upcoming")) return "UPCOMING";
    if (status.includes("ended")) return "ENDED";
    if (status.includes("continuing")) return "CONTINUING";
    return "UNKNOWN";
  }

  // --- Live download event tracking -------------------------------------
  function taskTmdbId(task: any): number | null {
    const direct = Number(task?.tmdb_id ?? task?.tmdbId);
    if (Number.isFinite(direct) && direct > 0) return direct;
    const match = String(task?.info_path || task?.infoPath || "").match(/\/(movie|tv)\/(\d+)/i);
    if (match?.[2]) {
      const parsed = Number(match[2]);
      if (Number.isFinite(parsed) && parsed > 0) return parsed;
    }
    return null;
  }

  function isActiveTaskFor(task: any, tmdbId: number): boolean {
    const taskId = taskTmdbId(task);
    if (!taskId || taskId !== tmdbId) return false;
    const state = String(task?.state || "").toUpperCase();
    return state !== "COMPLETED" && state !== "FAILED" && state !== "CANCELLED" && state !== "SKIPPED";
  }

  function cardTmdbId(): number | null {
    const raw = (item as any)?.tmdbId ?? (item as any)?.tmdb_id;
    const value = Number(raw);
    return Number.isFinite(value) && value > 0 ? value : null;
  }

  $effect(() => {
    const tmdbId = cardTmdbId();
    if (!tmdbId) return;

    const checkActive = () => {
      const inDownloads = Array.from(downloadStore.downloads.values()).some((task) =>
        isActiveTaskFor(task, tmdbId),
      );
      let inBatches = false;
      for (const tasks of downloadStore.batchItems.values()) {
        if (tasks.some((task) => isActiveTaskFor(task, tmdbId))) {
          inBatches = true;
          break;
        }
      }
      isDownloading = inDownloads || inBatches;
    };

    checkActive();

    const offUpdated = onDownloadEvent("TASK_UPDATED", (event) => {
      const task = event.detail;
      const taskId = taskTmdbId(task);
      if (!taskId || taskId !== tmdbId) return;
      const state = String(task?.state || "").toUpperCase();
      if (state === "COMPLETED") {
        isDownloading = false;
        liveStatusType = "green";
        liveStatusLabel = "DOWNLOADED · MONITORED";
      } else if (state === "FAILED" || state === "CANCELLED") {
        isDownloading = false;
      } else {
        isDownloading = true;
        liveStatusType = "purple";
        liveStatusLabel = "DOWNLOADING";
      }
    });

    const offCompleted = onDownloadEvent("TASK_COMPLETED", (event) => {
      const task = event.detail;
      const taskId = taskTmdbId(task);
      if (!taskId || taskId !== tmdbId) return;
      isDownloading = false;
      liveStatusType = "green";
      liveStatusLabel = "DOWNLOADED · MONITORED";
      fetchLibraryOverview().catch(() => {});
      downloadStore.fetchAll().catch(() => {});
    });

    return () => {
      offUpdated();
      offCompleted();
    };
  });

  // --- SPA navigation wrapper shared by all variants ----------------------
  function navigate() {
    if (onclick) {
      onclick();
    } else {
      goto(linkHref);
    }
  }
</script>

{#if viewMode === "list"}
  <MediaCardList
    {item}
    {isSeries}
    {epCount}
    {epFileCount}
    {progress}
    {missing}
    {statusColor}
    {resolvedStatusType}
    {resolvedStatusLabel}
    {showTopStatusBar}
    {showTopProgress}
    {linkHref}
    onclick={navigate}
  />
{:else if viewMode === "banner"}
  <MediaCardBanner
    {item}
    {badge}
    {isSeries}
    {statusColor}
    {resolvedStatusType}
    {resolvedStatusLabel}
    {showBadges}
    {showActions}
    {hideDetailsButton}
    {linkHref}
    onclick={navigate}
  />
{:else}
  <MediaCardGrid
    {item}
    {badge}
    {isSeries}
    {epCount}
    {epFileCount}
    {progress}
    {statusColor}
    {resolvedStatusType}
    {resolvedStatusLabel}
    {showTopStatusBar}
    {showTopProgress}
    {showScrimProgress}
    {linkHref}
    onclick={navigate}
  />
{/if}
