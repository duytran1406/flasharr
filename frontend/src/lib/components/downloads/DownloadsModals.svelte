<script lang="ts">
  import {
    CalendarDays,
    CircleAlert,
    CircleCheck,
    CirclePause,
    Clock,
    CloudCheck,
    Copy,
    Download,
    File,
    FingerprintPattern,
    FolderArchive,
    FolderHeart,
    FolderMinus,
    FolderOpen,
    Hash,
    Info,
    Link,
    Network,
    Pause,
    Play,
    RefreshCw,
    Route,
    Shapes,
    Timer,
    Trash2,
    X,
    Zap,
  } from 'lucide-svelte';
  import { Modal, Button, Badge } from '@media-set/core-ui';
  import {
    formatBytes,
    formatSpeed,
    formatETA,
    type DownloadTask,
  } from '$lib/stores/downloads.svelte';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';
  import {
    formatAddedDate,
    getBatchStatus,
    getStateColor,
    isActiveState,
    isDebridTask,
    isTorrentTask,
    normalizeSource,
    taskSource,
    type BatchDeleteTarget,
    type BatchGroup,
  } from './downloadsHelpers';
  import { formatSeasonLabel, parseMovieFromName, parseTvFromName } from './batchHierarchy';

  type BatchAction = 'pause' | 'resume' | 'retry' | 'redownload' | 'delete';

  interface Props {
    deleteConfirmTask: DownloadTask | null;
    deleteConfirmBatch: BatchDeleteTarget | null;
    detailsTask: DownloadTask | null;
    detailsBatch: BatchGroup | null;
    onHideDeleteConfirm: () => void;
    onHideBatchDeleteConfirm: () => void;
    onHideTaskDetails: () => void;
    onHideBatchDetails: () => void;
    onConfirmDelete: () => void;
    onConfirmBatchDelete: () => void;
    onBatchAction: (action: BatchAction, group: BatchGroup) => void;
    onCopySafeSource: (task: DownloadTask) => void;
  }

  let {
    deleteConfirmTask,
    deleteConfirmBatch,
    detailsTask,
    detailsBatch,
    onHideDeleteConfirm,
    onHideBatchDeleteConfirm,
    onHideTaskDetails,
    onHideBatchDetails,
    onConfirmDelete,
    onConfirmBatchDelete,
    onBatchAction,
    onCopySafeSource,
  }: Props = $props();

  function formatTaskHierarchyBreadcrumb(task: DownloadTask): string | null {
    const tv = parseTvFromName(task.filename);
    const isTv =
      task.media_kind === 'series' ||
      task.media_type === 'tv' ||
      (task.tvdb_id != null && task.tvdb_id > 0) ||
      task.target?.kind === 'episode' ||
      task.target?.kind === 'season' ||
      Boolean(tv?.isTv);
    if (isTv) {
      const series = task.tmdb_title || task.batch_name || tv?.seriesTitle;
      const season =
        task.target?.kind === 'episode' || task.target?.kind === 'season'
          ? task.target.season
          : (task.tmdb_season ?? tv?.season);
      const episode =
        task.target?.kind === 'episode' ? task.target.episode : (task.tmdb_episode ?? tv?.episode);
      const crumbs = [series].filter(Boolean) as string[];
      if (season != null) crumbs.push(formatSeasonLabel(season));
      if (season != null && episode != null) {
        crumbs.push(`S${String(season).padStart(2, '0')}E${String(episode).padStart(2, '0')}`);
      }
      return crumbs.length >= 2 ? crumbs.join(' › ') : (crumbs[0] ?? null);
    }

    const collection =
      task.collection_name ||
      (task.batch_id?.startsWith('media:collection') ? task.batch_name : null);
    const movie = parseMovieFromName(task.filename, task.tmdb_title, task.tmdb_year);
    if (collection) {
      return `${collection} › ${movie.displayLabel}`;
    }
    if (movie.isMovieLike && movie.displayLabel !== task.filename) {
      return movie.displayLabel;
    }
    return null;
  }

  function formatSourceBadgeText(source: string, provider: string): string {
    const norm = normalizeSource(source);
    if (norm === 'mixed') return 'MIXED SOURCES';
    if (norm === 'debrid') return `DEBRID · ${provider.toUpperCase()}`;
    if (norm === 'torrent') return 'TORRENT · EMBEDDED BT';
    if (norm === 'fshare' || provider.toLowerCase().includes('fshare')) {
      return 'FSHARE VIP · HTTPS';
    }
    return `${provider.toUpperCase()} · HTTPS`;
  }
</script>

<!-- Delete Confirmation Modal -->
<Modal
  open={!!deleteConfirmTask}
  onClose={onHideDeleteConfirm}
  maxWidth="420px"
  accent="var(--cui-danger)"
  ariaLabel="Confirm Delete Download"
>
  {#snippet header()}
    <div class="del-modal-title">
      <span class="del-modal-icon"><Trash2 size={24} aria-hidden="true" /></span>
      <div>
        <div class="del-modal-heading">Delete Download</div>
        <div class="del-modal-sub">This action cannot be undone</div>
      </div>
    </div>
    <button class="close-btn" onclick={onHideDeleteConfirm} aria-label="Close">
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <p class="del-confirm-text">Are you sure you want to delete this download?</p>
  <div class="del-filename-pill">
    <File size={16} aria-hidden="true" />
    <span class="del-filename-text">
      {deleteConfirmTask
        ? deleteConfirmTask.filename.length > 48
          ? deleteConfirmTask.filename.substring(0, 48) + '…'
          : deleteConfirmTask.filename
        : ''}
    </span>
  </div>
  <div class="del-warning-row">
    <span class="del-warn-icon"><FolderMinus size={18} aria-hidden="true" /></span>
    <p class="del-warn-text">
      <strong>Warning:</strong> The downloaded file will also be permanently deleted from disk.
    </p>
  </div>

  {#snippet footer()}
    <div class="del-modal-actions">
      <Button variant="ghost" size="md" onclick={onHideDeleteConfirm}>Cancel</Button>
      <Button variant="danger" size="md" onclick={onConfirmDelete}
        ><Trash2 size={16} aria-hidden="true" /> Delete Permanently</Button
      >
    </div>
  {/snippet}
</Modal>

<!-- Batch Delete Confirmation Modal -->
<Modal
  open={!!deleteConfirmBatch}
  onClose={onHideBatchDeleteConfirm}
  maxWidth="420px"
  accent="var(--cui-danger)"
  ariaLabel="Confirm Delete Batch"
>
  {#snippet header()}
    <div class="del-modal-title">
      <span class="del-modal-icon"><Trash2 size={24} aria-hidden="true" /></span>
      <div>
        <div class="del-modal-heading">Delete Batch</div>
        <div class="del-modal-sub">This action cannot be undone</div>
      </div>
    </div>
    <button class="close-btn" onclick={onHideBatchDeleteConfirm} aria-label="Close">
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <p class="del-confirm-text">Are you sure you want to delete this entire batch?</p>
  <div class="del-filename-pill">
    <FolderArchive size={16} aria-hidden="true" />
    <span class="del-filename-text">
      {deleteConfirmBatch
        ? deleteConfirmBatch.batchName.length > 48
          ? deleteConfirmBatch.batchName.substring(0, 48) + '…'
          : deleteConfirmBatch.batchName
        : ''}
    </span>
  </div>
  <div class="del-warning-row">
    <span class="del-warn-icon"><FolderMinus size={18} aria-hidden="true" /></span>
    <p class="del-warn-text">
      <strong>Warning:</strong> Deleting this batch will permanently remove
      {#if deleteConfirmBatch}
        <strong
          >{deleteConfirmBatch.itemCount}
          {deleteConfirmBatch.itemCount === 1 ? 'item' : 'items'}</strong
        >
      {/if}
      and all associated files from disk.
    </p>
  </div>

  {#snippet footer()}
    <div class="del-modal-actions">
      <Button variant="ghost" size="md" onclick={onHideBatchDeleteConfirm}>Cancel</Button>
      <Button variant="danger" size="md" onclick={onConfirmBatchDelete}
        ><Trash2 size={16} aria-hidden="true" /> Delete Batch</Button
      >
    </div>
  {/snippet}
</Modal>

<!-- Task Details Modal -->
<Modal
  open={!!detailsTask}
  onClose={onHideTaskDetails}
  maxWidth="600px"
  accent="var(--cui-primary)"
  ariaLabel="Download Details"
>
  {#snippet header()}
    <div class="detail-header-main">
      {#if detailsTask}
        {@const headerSource = taskSource(detailsTask)}
        {@const headerProvider =
          detailsTask.external_provider ||
          (headerSource === 'debrid'
            ? 'Debrid'
            : headerSource === 'torrent'
              ? 'Embedded BitTorrent'
              : 'Fshare')}
        <!-- Left: big fingerprint icon, UUID overlaid at bottom -->
        <button
          class="id-badge-pill"
          title="Click to copy full ID"
          onclick={() =>
            copyToClipboard(detailsTask.id).then((ok) =>
              ok ? toasts.success('ID copied') : toasts.error('Failed to copy'),
            )}
        >
          <span class="id-big-icon"><FingerprintPattern size={24} aria-hidden="true" /></span>
          <span class="id-overlay-text">{detailsTask.id.substring(0, 8)}</span>
        </button>
        <!-- Right: filename row + source & quality badges -->
        <div class="detail-name-block">
          {#if formatTaskHierarchyBreadcrumb(detailsTask)}
            <div class="detail-hierarchy-crumb">{formatTaskHierarchyBreadcrumb(detailsTask)}</div>
          {/if}
          <h3 class="filename-title" title={detailsTask.filename}>{detailsTask.filename}</h3>
          <div class="detail-badge-row">
            <Badge
              variant={headerSource === 'debrid'
                ? 'success'
                : headerSource === 'torrent'
                  ? 'info'
                  : 'primary'}
              size="sm"
            >
              {formatSourceBadgeText(headerSource, headerProvider)}
            </Badge>
            {#if detailsTask.quality}
              <Badge variant="purple" size="sm" title={detailsTask.quality}
                >{detailsTask.quality}</Badge
              >
            {/if}
          </div>
        </div>
      {/if}
    </div>
    <button class="close-btn" onclick={onHideTaskDetails} aria-label="Close">
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  {#if detailsTask}
    {@const torrent = isTorrentTask(detailsTask)}
    {@const debrid = isDebridTask(detailsTask)}
    {@const btih = detailsTask.info_hash || detailsTask.external_id || null}
    {@const providerName =
      detailsTask.external_provider ||
      (debrid ? 'Debrid' : torrent ? 'Embedded BitTorrent' : 'Fshare')}
    {@const stepTotal = detailsTask.step_total ?? 1}
    {@const stepIndex = detailsTask.step_index ?? 0}
    {@const planSummary =
      debrid && stepTotal > 1
        ? `Step ${stepIndex + 1}/${stepTotal} · ${providerName} HTTPS (BT fallback)`
        : debrid
          ? `${providerName} · Multi-Segment HTTPS`
          : torrent && stepIndex > 0
            ? `Step ${stepIndex + 1}/${stepTotal} · BitTorrent Fallback`
            : torrent
              ? 'Native BitTorrent Swarm'
              : `${providerName} · Multi-Segment HTTPS`}
    <!-- Main Progress & State -->
    <div class="details-hero-section">
      <div class="hero-stats">
        <div class="stat-block">
          <span class="label">STATUS</span><span
            class="value state-text"
            style="color:{getStateColor(detailsTask.state)};">{detailsTask.state}</span
          >
        </div>
        <div class="stat-block">
          <span class="label">PROGRESS</span><span class="value progress-text"
            >{detailsTask.progress.toFixed(1)}%</span
          >
        </div>
        <div class="stat-block">
          <span class="label">SPEED</span><span class="value speed-text"
            >{isActiveState(detailsTask.state) ? formatSpeed(detailsTask.speed || 0) : '--'}</span
          >
        </div>
      </div>

      <div class="hero-progress-container">
        <div class="progress-track">
          <div
            class="progress-bar-glow"
            style="width:{detailsTask.progress}%;background:{getStateColor(detailsTask.state)};"
          ></div>
        </div>
        <div class="progress-meta">
          <span>{formatBytes(detailsTask.downloaded || 0)}</span><span>OF</span><span
            >{detailsTask.size > 0 ? formatBytes(detailsTask.size) : 'Pending size'}</span
          >
        </div>
      </div>
    </div>

    <div class="details-grid-premium">
      <!-- Technical Details Section -->
      <div class="details-section">
        <div class="section-label">TRANSFER OVERVIEW</div>

        <div class="data-row-premium">
          <div class="data-item">
            <CalendarDays size={16} aria-hidden="true" />
            <div class="item-content">
              <span class="l">Added</span><span class="v"
                >{formatAddedDate(detailsTask.created_at)}</span
              >
            </div>
          </div>
          <div class="data-item">
            <Timer size={16} aria-hidden="true" />
            <div class="item-content">
              <span class="l"
                >{detailsTask.state === 'COMPLETED' ? 'Completed At' : 'Estimated Time'}</span
              ><span class="v">
                {detailsTask.state === 'COMPLETED'
                  ? detailsTask.completed_at
                    ? formatAddedDate(detailsTask.completed_at)
                    : '--'
                  : isActiveState(detailsTask.state)
                    ? formatETA(detailsTask.eta)
                    : '--'}
              </span>
            </div>
          </div>
        </div>

        <div class="data-row-premium">
          <div class="data-item">
            <Shapes size={16} aria-hidden="true" />
            <div class="item-content">
              <span class="l">Category</span><span class="v"
                >{detailsTask.category || 'General'}</span
              >
            </div>
          </div>
          <div class="data-item">
            <Route size={16} aria-hidden="true" />
            <div class="item-content">
              <span class="l">Execution Plan</span><span class="v">{planSummary}</span>
            </div>
          </div>
        </div>
      </div>

      <!-- Source & Transport Section -->
      <div class="details-section">
        <div class="section-label">SOURCE &amp; TRANSPORT</div>

        <div class="link-item-premium">
          <div class="link-info">
            <span class="link-icon"
              >{#if debrid}<Zap size={18} aria-hidden="true" />{:else if torrent}<Network
                  size={18}
                  aria-hidden="true"
                />{:else}<CloudCheck size={18} aria-hidden="true" />{/if}</span
            >
            <div class="link-text">
              <span class="l"
                >{debrid ? 'Debrid Service' : torrent ? 'Torrent Engine' : 'Host Resolver'}</span
              ><span class="v">
                {#if debrid}
                  {providerName} · Cached Direct HTTPS (1–16 segments)
                {:else if torrent}
                  {providerName} · Peer Swarm (DHT &amp; Trackers)
                {:else}
                  {providerName} · Direct Segmented HTTPS
                {/if}
              </span>
            </div>
          </div>
        </div>

        <div class="link-item-premium">
          <div class="link-info">
            <span class="link-icon"
              >{#if debrid || torrent}<Hash size={18} aria-hidden="true" />{:else}<Link
                  size={18}
                  aria-hidden="true"
                />{/if}</span
            >
            <div class="link-text">
              <span class="l"
                >{debrid || torrent ? 'Info Hash (BTIH)' : 'Source Host (Redacted)'}</span
              ><span class="v" title={btih || detailsTask.original_url || detailsTask.url || ''}>
                {#if debrid}
                  {btih || 'Direct Debrid Cloud Item'}
                {:else if torrent}
                  {btih ||
                    (detailsTask.state === 'QUEUED' ||
                    detailsTask.state === 'STARTING' ||
                    detailsTask.state === 'DOWNLOADING'
                      ? 'Fetching .torrent metadata…'
                      : 'Not embedded in .torrent URL')}
                {:else}
                  {detailsTask.original_url || detailsTask.url || 'Resolved server-side'}
                {/if}
              </span>
            </div>
          </div>
          {#if btih || (!debrid && !torrent && (detailsTask.original_url || detailsTask.url))}
            <button
              class="copy-tiny"
              aria-label={btih ? 'Copy info hash' : 'Copy source host'}
              title={btih ? 'Copy info hash' : 'Copy source host'}
              onclick={() => onCopySafeSource(detailsTask)}
            >
              <Copy size={16} aria-hidden="true" />
            </button>
          {/if}
        </div>

        {#if detailsTask.destination}
          <div class="link-item-premium">
            <div class="link-info">
              <span class="link-icon"><FolderOpen size={18} aria-hidden="true" /></span>
              <div class="link-text">
                <span class="l">Placed Library Path</span><span
                  class="v"
                  title={detailsTask.destination}>{detailsTask.destination}</span
                >
              </div>
            </div>
            <button
              class="copy-tiny"
              aria-label="Copy placed path"
              title="Copy placed path"
              onclick={() =>
                copyToClipboard(detailsTask.destination ?? '').then((ok) =>
                  ok ? toasts.success('Path copied') : toasts.error('Failed to copy path'),
                )}
            >
              <Copy size={16} aria-hidden="true" />
            </button>
          </div>
        {/if}

        {#if detailsTask.fallback_reason}
          <div class="fallback-note">
            <Info size={16} aria-hidden="true" />
            <span>Previous step fallback: {detailsTask.fallback_reason}</span>
          </div>
        {/if}
      </div>

      <!-- Error Handling -->
      {#if detailsTask.error_message}
        <div class="details-section error">
          <div class="section-label danger">LAST ERROR</div>
          <div class="error-box-premium">
            <CircleAlert size={16} aria-hidden="true" />
            <p>{detailsTask.error_message}</p>
          </div>
        </div>
      {/if}
    </div>

    <div class="details-footer-premium">
      <Button variant="ghost" size="md" onclick={onHideTaskDetails}>Close</Button>
    </div>
  {/if}
</Modal>

<!-- Batch Detail Modal -->
<Modal
  open={!!detailsBatch}
  onClose={onHideBatchDetails}
  maxWidth="680px"
  accent="var(--cui-secondary)"
  ariaLabel="Batch Download Details"
>
  {#snippet header()}
    <div class="detail-header-main">
      {#if detailsBatch}
        <!-- Left: big icon, UUID overlaid at bottom -->
        <button
          class="id-badge-pill"
          title="Click to copy full batch ID"
          onclick={() =>
            copyToClipboard(detailsBatch.batchId).then((ok) =>
              ok ? toasts.success('Batch ID copied') : toasts.error('Failed to copy'),
            )}
        >
          <span class="id-big-icon"><FolderHeart size={24} aria-hidden="true" /></span>
          <span class="id-overlay-text">{detailsBatch.batchId.substring(0, 8)}</span>
        </button>
        <!-- Right: batch name stacked -->
        <div class="detail-name-block">
          <h3 class="filename-title" title={detailsBatch.batchName}>{detailsBatch.batchName}</h3>
          <div class="detail-badge-row">
            {#if detailsBatch.hierarchyKind}
              <Badge variant="purple" size="sm">{detailsBatch.hierarchyKind.toUpperCase()}</Badge>
            {/if}
            <Badge
              variant={normalizeSource(detailsBatch.source) === 'debrid'
                ? 'success'
                : normalizeSource(detailsBatch.source) === 'torrent'
                  ? 'info'
                  : 'primary'}
              size="sm"
            >
              {formatSourceBadgeText(
                detailsBatch.source,
                normalizeSource(detailsBatch.source) === 'debrid' ? 'TorBox' : 'Fshare',
              )}
            </Badge>
            {#if detailsBatch.itemSummaryLabel}
              <span class="batch-detail-summary">{detailsBatch.itemSummaryLabel}</span>
            {/if}
          </div>
        </div>
      {/if}
    </div>
    <button class="close-btn" onclick={onHideBatchDetails} aria-label="Close">
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  {#if detailsBatch}
    {@const batchStatus = getBatchStatus(detailsBatch)}
    {@const estimatedTime =
      detailsBatch.speed > 0
        ? Math.ceil((detailsBatch.totalSize - detailsBatch.downloaded) / detailsBatch.speed)
        : 0}

    <!-- Hero Section: Stats & Progress -->
    <div class="details-hero-section">
      <div class="hero-stats">
        <div class="stat-block">
          <span class="label">STATUS</span><span
            class="value state-text"
            style="color:{batchStatus.color};"
          >
            {detailsBatch.completedCount === detailsBatch.totalItems && detailsBatch.totalItems > 0
              ? 'COMPLETED'
              : `${batchStatus.state} (${detailsBatch.completedCount}/${detailsBatch.totalItems})`}
          </span>
        </div>
        <div class="stat-block">
          <span class="label">PROGRESS</span><span class="value progress-text"
            >{detailsBatch.progress.toFixed(1)}%</span
          >
        </div>
        <div class="stat-block">
          <span class="label">SPEED</span><span class="value speed-text"
            >{detailsBatch.speed > 0 ? formatSpeed(detailsBatch.speed) : '0 B/s'}</span
          >
        </div>
      </div>

      <div class="hero-progress-container">
        <div class="progress-track">
          <div
            class="progress-bar-glow"
            style="width:{detailsBatch.progress}%;background:{batchStatus.color};"
          ></div>
        </div>
        <div class="progress-meta">
          <span>{formatBytes(detailsBatch.downloaded)}</span><span>OF</span><span
            >{formatBytes(detailsBatch.totalSize)}</span
          >
        </div>
      </div>
    </div>

    <!-- Statistics Grid -->
    <div class="details-grid-premium batch-stats-grid">
      <!-- Batch Overview -->
      <div class="details-section">
        <div class="section-label">BATCH OVERVIEW</div>

        <div class="batch-stats-compact">
          <div class="stat-row">
            <span class="stat-label-compact">Total Files:</span><span class="stat-value-compact"
              >{detailsBatch.totalItems}</span
            >
          </div>
          <div class="stat-row">
            <span class="stat-label-compact"
              ><span class="stat-icon"><CirclePause size={18} aria-hidden="true" /></span> Paused:</span
            ><span class="stat-value-compact" style="color:var(--cui-text-tertiary);"
              >{detailsBatch.pausedCount}</span
            >
          </div>
          <div class="stat-row">
            <span class="stat-label-compact"
              ><span class="stat-icon" style="color:var(--cui-secondary)"
                ><CircleCheck size={18} aria-hidden="true" /></span
              > Completed:</span
            ><span class="stat-value-compact" style="color:var(--cui-secondary);"
              >{detailsBatch.completedCount}</span
            >
          </div>
          <div class="stat-row">
            <span class="stat-label-compact"
              ><span class="stat-icon" style="color:var(--cui-warning)"
                ><Clock size={18} aria-hidden="true" /></span
              > Queued:</span
            ><span class="stat-value-compact" style="color:var(--cui-warning);"
              >{detailsBatch.queuedCount}</span
            >
          </div>
          <div class="stat-row">
            <span class="stat-label-compact"
              ><span class="stat-icon" style="color:var(--cui-primary)"
                ><Download size={18} aria-hidden="true" /></span
              > Downloading:</span
            ><span class="stat-value-compact" style="color:var(--cui-primary);"
              >{detailsBatch.activeCount}</span
            >
          </div>
          <div class="stat-row">
            <span class="stat-label-compact"
              ><span class="stat-icon" style="color:var(--cui-danger)"
                ><CircleAlert size={18} aria-hidden="true" /></span
              > Failed:</span
            ><span class="stat-value-compact" style="color:var(--cui-danger);"
              >{detailsBatch.failedCount}</span
            >
          </div>
        </div>
      </div>

      <!-- Timing Info -->
      <div class="details-section">
        <div class="section-label">TIMING INFO</div>

        <div class="batch-stats-compact">
          <div class="stat-row">
            <span class="stat-label-compact"
              ><span class="stat-icon"><CalendarDays size={18} aria-hidden="true" /></span> Created:</span
            ><span class="stat-value-compact">{formatAddedDate(detailsBatch.createdAt)}</span>
          </div>
          <div class="stat-row">
            <span class="stat-label-compact"
              ><span class="stat-icon"><Timer size={18} aria-hidden="true" /></span> Est. Complete:</span
            ><span class="stat-value-compact">
              {detailsBatch.completedCount === detailsBatch.totalItems &&
              detailsBatch.totalItems > 0
                ? 'Completed'
                : estimatedTime > 0
                  ? formatETA(estimatedTime)
                  : '--'}
            </span>
          </div>
        </div>
      </div>
    </div>

    <!-- Batch Actions Footer -->
    <div class="details-footer-premium batch-actions-footer">
      <div class="batch-action-buttons">
        <Button
          size="sm"
          onclick={() => onBatchAction('resume', detailsBatch)}
          disabled={detailsBatch.pausedCount === 0 && detailsBatch.queuedCount === 0}
          ><Play size={16} aria-hidden="true" /> Resume All</Button
        >
        <Button
          size="sm"
          onclick={() => onBatchAction('pause', detailsBatch)}
          disabled={detailsBatch.activeCount === 0}
          ><Pause size={16} aria-hidden="true" /> Pause All</Button
        >
        <Button
          variant="danger"
          size="sm"
          onclick={() => onBatchAction('retry', detailsBatch)}
          disabled={detailsBatch.failedCount === 0}
          ><RefreshCw size={16} aria-hidden="true" /> Retry Failed</Button
        >
      </div>
      <Button variant="ghost" size="sm" onclick={onHideBatchDetails}>Close</Button>
    </div>
  {/if}
</Modal>

<style>
  .close-btn {
    background: none;
    border: 0;
    color: var(--cui-text-secondary);
    cursor: pointer;
    padding: 0;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    border-radius: 8px;
  }
  .del-modal-title {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    flex: 1;
    min-width: 0;
  }
  .del-modal-icon {
    font-size: 1.6rem;
    color: var(--cui-danger);
    flex-shrink: 0;
  }
  .del-modal-heading {
    font-size: 1rem;
    font-weight: 800;
    color: var(--cui-danger);
    font-family: var(--cui-font-mono);
    letter-spacing: 0.04em;
  }
  .del-modal-sub {
    font-size: 0.72rem;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono);
    margin-top: 2px;
  }
  .del-confirm-text {
    font-size: 0.88rem;
    color: var(--cui-text-secondary);
    margin: 0 0 1.1rem;
    line-height: 1.5;
  }
  .del-filename-pill {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    padding: 0.6rem 0.85rem;
    margin-bottom: 1rem;
    font-size: 0.78rem;
    font-family: var(--cui-font-mono);
    color: var(--cui-text-primary);
    word-break: break-all;
  }
  .del-filename-pill :global(svg) {
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }
  .del-filename-text {
    flex: 1;
    min-width: 0;
  }
  .del-warning-row {
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    background: color-mix(in srgb, var(--cui-danger) 8%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 24%, transparent);
    border-radius: var(--cui-radius-md);
    padding: 0.7rem 0.85rem;
  }
  .del-warn-icon {
    font-size: 1.1rem;
    color: var(--cui-danger);
    flex-shrink: 0;
    margin-top: 1px;
  }
  .del-warn-text {
    margin: 0;
    font-size: 0.78rem;
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }
  .del-warn-text strong {
    color: var(--cui-danger);
  }
  .del-modal-actions {
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: flex-end;
    gap: 0.65rem;
    margin-inline: -1rem;
  }
  .detail-header-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: row;
    align-items: stretch;
    gap: 0.75rem;
  }
  .id-badge-pill {
    position: relative;
    align-self: stretch;
    flex-shrink: 0;
    background: none;
    border: none;
    border-radius: 0;
    min-width: 3rem;
    padding: 0.15rem 0.35rem 0;
    cursor: pointer;
    overflow: hidden;
    transition: opacity 0.18s;
  }
  .id-big-icon {
    font-size: 3rem !important;
    color: var(--cui-primary);
    opacity: 0.45;
    display: block;
    line-height: 1;
    transition: opacity 0.18s;
  }
  .id-badge-pill:hover .id-big-icon {
    opacity: 0.85;
  }
  .id-overlay-text {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    padding: 0.1rem 0.2rem;
    background: var(--cui-glass-heavy);
    -webkit-backdrop-filter: blur(4px);
    backdrop-filter: blur(4px);
    font-family: var(--cui-font-mono);
    font-size: 0.48rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    color: var(--cui-primary);
    text-align: center;
    line-height: 1.4;
    pointer-events: none;
  }
  .detail-name-block {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 0.35rem;
  }
  .detail-badge-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }
  .detail-hierarchy-crumb {
    font-family: var(--cui-font-mono);
    font-size: 0.65rem;
    font-weight: 700;
    letter-spacing: 0.05em;
    color: var(--cui-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .batch-detail-summary {
    font-family: var(--cui-font-mono);
    font-size: 0.66rem;
    font-weight: 600;
    color: var(--cui-text-tertiary);
  }
  .fallback-note {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.65rem 0.85rem;
    border-radius: var(--cui-radius-md);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 30%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 8%, transparent);
    color: var(--cui-text-secondary);
    font-size: 0.76rem;
    line-height: 1.4;
  }
  .fallback-note :global(svg) {
    color: var(--cui-gold);
    flex-shrink: 0;
  }
  .filename-title {
    margin: 0;
    font-size: 1.1rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    letter-spacing: -0.01em;
  }
  .details-hero-section {
    padding: 2rem;
    background: var(--cui-surface-hover);
  }
  .hero-stats {
    display: flex;
    justify-content: space-between;
    margin-bottom: 1.5rem;
  }
  .stat-block {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .stat-block .label {
    font-size: 0.6rem;
    font-weight: 900;
    color: var(--cui-text-tertiary);
    letter-spacing: 0.15em;
  }
  .stat-block .value {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 1.1rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .hero-progress-container {
    margin-top: 1rem;
  }
  .progress-track {
    height: 8px;
    background: var(--cui-input-bg);
    border-radius: 4px;
    overflow: hidden;
    position: relative;
  }
  .progress-bar-glow {
    height: 100%;
    transition: width var(--cui-duration-fast) var(--cui-ease-standard);
    position: relative;
  }
  .progress-meta {
    display: flex;
    justify-content: center;
    gap: 0.5rem;
    margin-top: 0.75rem;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.7rem;
    font-weight: 700;
    color: var(--cui-text-tertiary);
  }
  .progress-meta span:nth-child(2) {
    opacity: 0.4;
    font-size: 0.6rem;
  }
  .details-grid-premium {
    padding: 0 2rem 2rem;
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
    flex: 1;
    overflow-y: auto;
  }
  .details-section {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }
  .section-label {
    font-size: 0.65rem;
    font-weight: 900;
    color: var(--cui-primary);
    letter-spacing: 0.1em;
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }
  .section-label:after {
    content: '';
    flex: 1;
    height: 1px;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 24%, transparent),
      transparent
    );
  }
  .section-label.danger {
    color: var(--cui-danger);
  }
  .section-label.danger:after {
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-danger) 24%, transparent),
      transparent
    );
  }
  .data-row-premium {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1.5rem;
  }
  .data-item {
    display: flex;
    align-items: center;
    gap: 0.85rem;
  }
  .data-item :global(svg) {
    color: var(--cui-text-tertiary);
  }
  .item-content {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
  }
  .item-content .l {
    font-size: 0.65rem;
    color: var(--cui-text-tertiary);
    font-weight: 600;
  }
  .item-content .v {
    font-size: 0.85rem;
    color: var(--cui-text-primary);
    font-weight: 600;
  }
  .link-item-premium {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.85rem 1rem;
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-md);
    gap: 1rem;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .link-item-premium:hover {
    background: color-mix(in srgb, var(--cui-text-primary) 5%, transparent);
    border-color: var(--cui-glass-border-active);
  }
  .link-info {
    display: flex;
    align-items: center;
    gap: 1rem;
    min-width: 0;
  }
  .link-icon {
    font-size: 1.25rem;
    color: var(--cui-primary);
  }
  .link-text {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
  }
  .link-text .l {
    font-size: 0.6rem;
    font-weight: 800;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
  }
  .link-text .v {
    font-size: 0.75rem;
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .copy-tiny {
    background: transparent;
    border: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    transition: all 0.2s;
    padding: 0.4rem;
    border-radius: 6px;
  }
  .copy-tiny:hover {
    color: var(--cui-primary);
    background: var(--cui-surface-active);
  }
  .error-box-premium {
    display: flex;
    gap: 1rem;
    padding: 1.25rem;
    background: color-mix(in srgb, var(--cui-danger) 7%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 20%, transparent);
    border-radius: var(--cui-radius-md);
    align-items: flex-start;
  }
  .error-box-premium :global(svg) {
    color: var(--cui-danger);
  }
  .error-box-premium p {
    margin: 0;
    font-size: 0.8rem;
    color: var(--cui-danger);
    line-height: 1.5;
  }
  .details-footer-premium {
    padding: 1.25rem 1.5rem;
    border-top: 1px solid var(--cui-glass-border);
    display: flex;
    justify-content: flex-end;
    background: var(--cui-surface-1);
  }
  .batch-stats-grid {
    grid-template-columns: 1fr 1fr;
  }
  .batch-stats-compact {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.5rem 1rem;
    margin-top: 0.75rem;
  }
  .stat-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.5rem 0;
  }
  .stat-label-compact {
    font-size: 0.875rem;
    color: var(--cui-text-secondary);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .stat-icon {
    font-size: 0.9rem !important;
    color: var(--cui-text-tertiary);
    vertical-align: middle;
  }
  .stat-value-compact {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.875rem;
    font-weight: 700;
    color: var(--cui-text-primary);
  }
  .batch-actions-footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
  }
  .batch-actions-footer :global(button) {
    flex-shrink: 0;
  }
  .batch-action-buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  @media (max-width: 767px) {
    .details-hero-section {
      padding: 1rem;
    }
    .hero-stats {
      gap: 0.75rem;
      flex-wrap: wrap;
    }
    .details-grid-premium {
      padding: 0 1rem 1rem;
      gap: 1rem;
    }
    .data-row-premium,
    .batch-stats-grid,
    .batch-stats-compact {
      grid-template-columns: 1fr;
    }
    .batch-actions-footer,
    .del-modal-actions {
      flex-direction: column;
      align-items: stretch;
    }
    .batch-action-buttons {
      flex-direction: column;
    }
    .filename-title {
      white-space: normal;
    }
    .details-footer-premium {
      padding: 1rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .progress-bar-glow,
    .link-item-premium,
    .copy-tiny,
    .id-big-icon,
    .id-badge-pill {
      transition: none !important;
    }
  }
</style>
