<script lang="ts">
  import { ConfirmDialog, Modal, Button, Badge, Tag, mediaKindBadge, sourceBadge } from '@media-set/core-ui';
  import {
    CalendarDays,
    CircleAlert,
    CircleCheck,
    CirclePause,
    Clock,
    Copy,
    Download,
    ExternalLink,
    FingerprintPattern,
    FolderHeart,
    FolderOpen,
    Hash,
    Info,
    Layers,
    Link,
    Network,
    Pause,
    Play,
    Radio,
    RefreshCw,
    Route,
    Scale,
    Shapes,
    ShieldCheck,
    Square,
    Timer,
    X,
  } from 'lucide-svelte';
  import {
    downloadStore,
    formatBytes,
    formatSpeed,
    formatETA,
    type DownloadTask,
  } from '$lib/stores/downloads.svelte';
  import type { TorrentInspectDto } from '$lib/api/generated/TorrentInspectDto';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';
  import {
    formatAddedDate,
    getBatchStatus,
    getStateColor,
    isActiveState,
    isDebridTask,
    isTorrentTask,
    resolveBatchMediaInfoPath,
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
    onOpenInfo?: (task: DownloadTask) => void;
    onOpenBatchInfo?: (group: BatchGroup) => void;
    onEvaluateTask?: (task: DownloadTask) => void;
    readOnly?: boolean;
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
    onOpenInfo,
    onOpenBatchInfo,
    onEvaluateTask,
    readOnly = false,
  }: Props = $props();

  let torrentInfo = $state<TorrentInspectDto | null>(null);
  let torrentLoading = $state(false);
  let torrentError = $state<string | null>(null);
  let torrentActionBusy = $state<string | null>(null);
  let lastInspectedTaskId = $state<string | null>(null);

  async function loadTorrentInfo(taskId: string) {
    torrentLoading = true;
    torrentError = null;
    try {
      const info = await downloadStore.inspectTorrent(taskId);
      if (detailsTask?.id === taskId) {
        torrentInfo = info;
      }
    } catch (err) {
      if (detailsTask?.id === taskId) {
        torrentError = err instanceof Error ? err.message : 'Unable to load torrent details';
      }
    } finally {
      if (detailsTask?.id === taskId) {
        torrentLoading = false;
      }
    }
  }

  $effect(() => {
    const task = detailsTask;
    const isNativeBt = Boolean(task && isTorrentTask(task) && !isDebridTask(task));
    if (!task || !isNativeBt) {
      torrentInfo = null;
      torrentError = null;
      torrentLoading = false;
      lastInspectedTaskId = null;
      return;
    }
    if (lastInspectedTaskId === task.id) return;
    lastInspectedTaskId = task.id;
    torrentInfo = null;
    void loadTorrentInfo(task.id);
  });

  async function runTorrentAction(
    action: 'reannounce' | 'recheck' | 'stop-seeding',
    taskId: string,
  ) {
    torrentActionBusy = action;
    try {
      if (action === 'reannounce') {
        const res = await downloadStore.reannounceTorrent(taskId);
        if (res.data?.torrent) torrentInfo = res.data.torrent;
        else void loadTorrentInfo(taskId);
      } else if (action === 'recheck') {
        await downloadStore.recheckTorrent(taskId);
        void loadTorrentInfo(taskId);
      } else {
        await downloadStore.stopSeedingTorrent(taskId);
        void loadTorrentInfo(taskId);
      }
    } finally {
      torrentActionBusy = null;
    }
  }

  function formatCompactCrumb(task: DownloadTask): string | null {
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
      if (series && season != null && episode != null) {
        return `${series} › S${String(season).padStart(2, '0')}E${String(episode).padStart(2, '0')}`;
      }
      if (series && season != null) return `${series} › ${formatSeasonLabel(season)}`;
      return series || null;
    }

    const collection =
      task.collection_name ||
      (task.batch_id?.startsWith('media:collection') ? task.batch_name : null);
    const movie = parseMovieFromName(task.filename, task.tmdb_title, task.tmdb_year);
    if (collection) return `${collection} › ${movie.displayLabel}`;
    return null;
  }

  function shortMethodLabel(task: DownloadTask): string {
    const torrent = isTorrentTask(task);
    const debrid = isDebridTask(task);
    const provider = task.external_provider || (debrid ? 'Debrid' : torrent ? 'BT' : 'Fshare');
    const stepTotal = task.step_total ?? 1;
    const stepIndex = task.step_index ?? 0;
    const suffix = stepTotal > 1 ? ` · ${stepIndex + 1}/${stepTotal}` : '';
    if (debrid) return `${provider} HTTPS${suffix}`;
    if (torrent) return stepIndex > 0 ? `BT Fallback${suffix}` : `BT Swarm${suffix}`;
    return `${provider} VIP${suffix}`;
  }

  function formatBatchStructure(group: BatchGroup): string {
    if (group.hierarchyKind === 'series' && group.seasons && group.seasons.length > 0) {
      const sc = group.seasons.length;
      const epCount = group.seasons.reduce((acc, s) => acc + s.episodes.length, 0);
      return `${sc} ${sc === 1 ? 'season' : 'seasons'} · ${epCount} ${epCount === 1 ? 'ep' : 'eps'}`;
    }
    if (group.itemSummaryLabel) return group.itemSummaryLabel;
    return `${group.totalItems} ${group.totalItems === 1 ? 'item' : 'items'}`;
  }

  function segPct(count: number, total: number): number {
    if (total <= 0 || count <= 0) return 0;
    return (count / total) * 100;
  }
</script>

<!-- Delete Confirmation Modal -->
<ConfirmDialog
  open={!!deleteConfirmTask}
  onClose={onHideDeleteConfirm}
  onConfirm={onConfirmDelete}
  title="Delete Download"
  description={deleteConfirmTask
    ? deleteConfirmTask.state === 'COMPLETED' && deleteConfirmTask.destination
      ? `Remove "${deleteConfirmTask.filename}" from Downloads and delete any remaining temporary files in download storage? The imported file in your Library will be kept.`
      : `Delete "${deleteConfirmTask.filename}"? Downloaded files in download storage will be permanently deleted from disk. This action cannot be undone.`
    : 'This action cannot be undone.'}
  tone="danger"
  confirmLabel="Delete Permanently"
  cancelLabel="Cancel"
/>

<!-- Batch Delete Confirmation Modal -->
<ConfirmDialog
  open={!!deleteConfirmBatch}
  onClose={onHideBatchDeleteConfirm}
  onConfirm={onConfirmBatchDelete}
  title="Delete Batch"
  description={deleteConfirmBatch
    ? `Delete "${deleteConfirmBatch.batchName}" and all ${deleteConfirmBatch.itemCount} ${deleteConfirmBatch.itemCount === 1 ? 'item' : 'items'} with associated files from disk? This action cannot be undone.`
    : 'This action cannot be undone.'}
  tone="danger"
  confirmLabel="Delete Batch"
  cancelLabel="Cancel"
/>

<!-- Task Details Modal (visual-zoned, zero-scroll Obsidian layout) -->
<Modal
  open={!!detailsTask}
  onClose={onHideTaskDetails}
  maxWidth="720px"
  accent="var(--cui-primary)"
  ariaLabel="Download Details"
>
  {#snippet header()}
    {#if detailsTask}
      {@const headerSource = taskSource(detailsTask)}
      {@const tSrc = sourceBadge(headerSource)}
      {@const crumb = formatCompactCrumb(detailsTask)}
      <div class="dm-head">
        <button
          type="button"
          class="dm-id-tile"
          title="Copy full task ID"
          onclick={() =>
            copyToClipboard(detailsTask.id).then((ok) =>
              ok ? toasts.success('ID copied') : toasts.error('Failed to copy'),
            )}
        >
          <FingerprintPattern size={18} aria-hidden="true" />
          <span class="mono">{detailsTask.id.substring(0, 8)}</span>
        </button>
        <div class="dm-head-info">
          <h3 class="modal-title dm-title" title={detailsTask.filename}>
            {detailsTask.filename}
          </h3>
          <div class="dm-badges">
            <Badge tone={tSrc.tone} size="xs" text={tSrc.label} />
            {#if detailsTask.quality}
              <Tag variant="format" size="xs" label={detailsTask.quality} title={detailsTask.quality} />
            {/if}
            {#if crumb}
              <span class="dm-crumb-pill" title={crumb}>{crumb}</span>
            {/if}
          </div>
        </div>
      </div>
    {/if}
    <button class="cui-icon-button" onclick={onHideTaskDetails} aria-label="Close">
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  {#if detailsTask}
    {@const torrent = isTorrentTask(detailsTask)}
    {@const debrid = isDebridTask(detailsTask)}
    {@const btih = detailsTask.info_hash || detailsTask.external_id || null}
    {@const active = isActiveState(detailsTask.state)}
    {@const stateColor = getStateColor(detailsTask.state)}
    {@const progressClamped = Math.max(0, Math.min(100, detailsTask.progress || 0))}
    {@const nodeOneValue = btih
      ? btih
      : debrid
        ? 'Direct Debrid Cloud'
        : torrent
          ? active || detailsTask.state === 'QUEUED'
            ? 'Fetching metadata…'
            : 'Embedded in torrent'
          : detailsTask.original_url || detailsTask.url || 'Resolved server-side'}

    <div class="dm-stack">
      <!-- Zone 1: Telemetry Hero -->
      <div class="dm-zone dm-hero" style:--hero-accent={stateColor}>
        <div class="dm-hero-kpis">
          <div class="dm-kpi">
            <span class="dm-kpi-lbl">Status</span>
            <span class="dm-kpi-val dm-kpi-state" style:color={stateColor}>
              <span class="dm-dot" aria-hidden="true"></span>
              {detailsTask.state}
            </span>
            <span class="dm-kpi-sub">{detailsTask.category || 'General'}</span>
          </div>
          <div class="dm-kpi">
            <span class="dm-kpi-lbl">Progress</span>
            <span class="dm-kpi-val mono">{progressClamped.toFixed(1)}%</span>
            <span class="dm-kpi-sub mono">
              {formatBytes(detailsTask.downloaded || 0)} / {detailsTask.size > 0
                ? formatBytes(detailsTask.size)
                : 'Pending'}
            </span>
          </div>
          <div class="dm-kpi">
            <span class="dm-kpi-lbl">Speed</span>
            <span class="dm-kpi-val mono">
              {active
                ? formatSpeed(detailsTask.speed || 0)
                : detailsTask.state === 'COMPLETED'
                  ? 'Done'
                  : 'Idle'}
            </span>
            <span class="dm-kpi-sub mono">
              {#if active}
                ETA {formatETA(detailsTask.eta)}
              {:else if detailsTask.state === 'COMPLETED' && detailsTask.completed_at}
                {formatAddedDate(detailsTask.completed_at)}
              {:else}
                {formatAddedDate(detailsTask.created_at)}
              {/if}
            </span>
          </div>
        </div>
        <div class="dm-track" aria-hidden="true">
          <div
            class="dm-track-fill"
            style:width={`${progressClamped}%`}
            style:background={stateColor}
          ></div>
        </div>
      </div>

      <!-- Zone 2: Framed Transfer & Access Nodes -->
      <div class="dm-zones-2col">
        <section class="dm-zone" aria-label="Transfer metadata">
          <div class="dm-zone-head"><span>Transfer</span></div>
          <div class="dm-mini-grid">
            <div class="dm-mini">
              <span class="dm-mini-icon"><CalendarDays size={14} aria-hidden="true" /></span>
              <div class="dm-mini-copy">
                <span class="dm-mini-lbl">Added</span>
                <span class="dm-mini-val mono">{formatAddedDate(detailsTask.created_at)}</span>
              </div>
            </div>
            <div class="dm-mini">
              <span class="dm-mini-icon"><Timer size={14} aria-hidden="true" /></span>
              <div class="dm-mini-copy">
                <span class="dm-mini-lbl">
                  {detailsTask.state === 'COMPLETED' ? 'Completed' : 'ETA'}
                </span>
                <span class="dm-mini-val mono">
                  {detailsTask.state === 'COMPLETED'
                    ? detailsTask.completed_at
                      ? formatAddedDate(detailsTask.completed_at)
                      : '--'
                    : active
                      ? formatETA(detailsTask.eta)
                      : '--'}
                </span>
              </div>
            </div>
            <div class="dm-mini">
              <span class="dm-mini-icon"><Route size={14} aria-hidden="true" /></span>
              <div class="dm-mini-copy">
                <span class="dm-mini-lbl">Method</span>
                <span class="dm-mini-val" title={shortMethodLabel(detailsTask)}>
                  {shortMethodLabel(detailsTask)}
                </span>
              </div>
            </div>
            <div class="dm-mini">
              <span class="dm-mini-icon"><Shapes size={14} aria-hidden="true" /></span>
              <div class="dm-mini-copy">
                <span class="dm-mini-lbl">Category</span>
                <span class="dm-mini-val">{detailsTask.category || 'General'}</span>
              </div>
            </div>
          </div>
        </section>

        <section class="dm-zone" aria-label="Access nodes">
          <div class="dm-zone-head"><span>Access Nodes</span></div>
          <div class="dm-nodes">
            <div class="dm-node">
              <span class="dm-node-icon">
                {#if debrid || torrent}
                  <Hash size={15} aria-hidden="true" />
                {:else}
                  <Link size={15} aria-hidden="true" />
                {/if}
              </span>
              <div class="dm-node-copy">
                <span class="dm-node-lbl">
                  {debrid || torrent ? 'Info Hash' : 'Source Host'}
                </span>
                <span class="dm-node-val mono" title={nodeOneValue}>{nodeOneValue}</span>
              </div>
              {#if btih || (!debrid && !torrent && (detailsTask.original_url || detailsTask.url))}
                <button
                  type="button"
                  class="dm-copy-btn"
                  aria-label={btih ? 'Copy info hash' : 'Copy source host'}
                  title={btih ? 'Copy info hash' : 'Copy source host'}
                  onclick={() => onCopySafeSource(detailsTask)}
                >
                  <Copy size={14} aria-hidden="true" />
                </button>
              {/if}
            </div>

            <div class="dm-node">
              <span class="dm-node-icon"><FolderOpen size={15} aria-hidden="true" /></span>
              <div class="dm-node-copy">
                <span class="dm-node-lbl">Library Path</span>
                <span
                  class="dm-node-val mono"
                  class:is-muted={!detailsTask.destination}
                  title={detailsTask.destination || 'Pending import'}
                >
                  {detailsTask.destination || 'Pending import'}
                </span>
              </div>
              {#if detailsTask.destination}
                <button
                  type="button"
                  class="dm-copy-btn"
                  aria-label="Copy library path"
                  title="Copy library path"
                  onclick={() =>
                    copyToClipboard(detailsTask.destination ?? '').then((ok) =>
                      ok ? toasts.success('Path copied') : toasts.error('Failed to copy path'),
                    )}
                >
                  <Copy size={14} aria-hidden="true" />
                </button>
              {/if}
            </div>
          </div>
        </section>
      </div>

      <!-- Zone 3: BitTorrent Swarm Inspector (native BitTorrent only) -->
      {#if torrent && !debrid}
        <section class="dm-zone dm-bt-zone" aria-label="BitTorrent swarm">
          <div class="dm-bt-head">
            <span class="dm-bt-title">
              <Network size={14} aria-hidden="true" />
              BitTorrent Swarm
              {#if torrentInfo?.is_private}
                <span class="dm-bt-tag dm-bt-tag--warn">Private</span>
              {/if}
              {#if torrentInfo?.seeding}
                <span class="dm-bt-tag dm-bt-tag--ok">Seeding</span>
              {/if}
            </span>
            <div class="dm-bt-actions">
              <button
                type="button"
                class="dm-bt-btn"
                disabled={torrentLoading || torrentActionBusy !== null}
                onclick={() => void loadTorrentInfo(detailsTask.id)}
              >
                <RefreshCw size={12} aria-hidden="true" />
                Refresh
              </button>
              {#if !readOnly && (detailsTask.state === 'DOWNLOADING' || detailsTask.state === 'STARTING' || torrentInfo?.seeding)}
                <button
                  type="button"
                  class="dm-bt-btn dm-bt-btn--primary"
                  disabled={torrentActionBusy !== null}
                  onclick={() => void runTorrentAction('reannounce', detailsTask.id)}
                >
                  <Radio size={12} aria-hidden="true" />
                  {torrentActionBusy === 'reannounce' ? 'Announcing…' : 'Re-announce'}
                </button>
              {/if}
              {#if !readOnly && (detailsTask.state === 'DOWNLOADING' || detailsTask.state === 'STARTING' || detailsTask.state === 'PAUSED' || detailsTask.state === 'QUEUED')}
                <button
                  type="button"
                  class="dm-bt-btn"
                  disabled={torrentActionBusy !== null}
                  onclick={() => void runTorrentAction('recheck', detailsTask.id)}
                >
                  <ShieldCheck size={12} aria-hidden="true" />
                  {torrentActionBusy === 'recheck' ? 'Rechecking…' : 'Recheck'}
                </button>
              {/if}
              {#if !readOnly && torrentInfo?.seeding}
                <button
                  type="button"
                  class="dm-bt-btn dm-bt-btn--danger"
                  disabled={torrentActionBusy !== null}
                  onclick={() => void runTorrentAction('stop-seeding', detailsTask.id)}
                >
                  <Square size={12} aria-hidden="true" />
                  Stop Seeding
                </button>
              {/if}
            </div>
          </div>

          {#if torrentLoading && !torrentInfo}
            <p class="dm-bt-note">Loading swarm status…</p>
          {:else if torrentError}
            <p class="dm-bt-note dm-bt-note--err">{torrentError}</p>
          {:else if torrentInfo}
            <div class="dm-bt-stats mono">
              <div class="dm-bt-stat">
                <span class="dm-bt-lbl">Peers</span>
                <span>{torrentInfo.peers_live} live · {torrentInfo.peers_seeders} seed · {torrentInfo.peers_seen} seen</span>
              </div>
              <div class="dm-bt-stat">
                <span class="dm-bt-lbl">Listen Port</span>
                <span>{torrentInfo.listen_port ? `:${torrentInfo.listen_port} (TCP)` : '—'}</span>
              </div>
              <div class="dm-bt-stat">
                <span class="dm-bt-lbl">Pieces</span>
                <span>
                  {torrentInfo.downloaded_pieces}/{torrentInfo.total_pieces}
                  {#if torrentInfo.piece_length > 0}
                    ({formatBytes(torrentInfo.piece_length)})
                  {/if}
                </span>
              </div>
              <div class="dm-bt-stat">
                <span class="dm-bt-lbl">Uploaded</span>
                <span>
                  {formatBytes(torrentInfo.uploaded_bytes)} · {torrentInfo.ratio.toFixed(2)}x · {formatSpeed(torrentInfo.upload_speed_bps)}
                </span>
              </div>
            </div>

            {#if torrentInfo.trackers.length > 0}
              <div class="dm-bt-trackers mono">
                <span class="dm-bt-lbl">Trackers</span>
                <div class="dm-bt-tracker-list">
                  {#each torrentInfo.trackers as tr (tr)}
                    <span class="dm-bt-tracker" title={tr}>{tr}</span>
                  {/each}
                </div>
              </div>
            {/if}

            {#if torrentInfo.peers.length > 0}
              <div class="dm-bt-peers-wrap">
                <table class="dm-bt-peers mono">
                  <thead>
                    <tr>
                      <th>Peer</th>
                      <th>Dir</th>
                      <th>Client</th>
                      <th>Proto</th>
                      <th>Down</th>
                      <th>Up</th>
                      <th>Err</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each torrentInfo.peers as peer (peer.addr)}
                      <tr>
                        <td title={peer.addr}>{peer.addr}</td>
                        <td>
                          <span class="dm-bt-dir" class:dm-bt-dir--in={peer.incoming}>
                            {peer.incoming ? 'IN' : 'OUT'}
                          </span>
                        </td>
                        <td class="dm-bt-client" title={peer.client_name ?? 'Unknown'}>
                          {peer.client_name ?? '—'}
                        </td>
                        <td>{(peer.conn_kind ?? 'tcp').toUpperCase()}</td>
                        <td>{formatBytes(peer.fetched_bytes)}</td>
                        <td>{formatBytes(peer.uploaded_bytes)}</td>
                        <td>{peer.errors}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            {:else}
              <p class="dm-bt-note">
                {torrentInfo.state === 'initializing'
                  ? 'Hash checking files before connecting to peers.'
                  : torrentInfo.state === 'inactive'
                    ? 'Torrent is not loaded in the live engine session.'
                    : 'No connected peers yet. Try Re-announce to refresh tracker peers.'}
              </p>
            {/if}
          {/if}
        </section>
      {/if}

      <!-- Zone 4: Conditional Alerts -->
      {#if detailsTask.fallback_reason}
        <div class="dm-alert dm-alert--warn" title={detailsTask.fallback_reason}>
          <Info size={14} aria-hidden="true" />
          <span class="dm-alert-text">{detailsTask.fallback_reason}</span>
        </div>
      {/if}

      {#if detailsTask.error_message}
        <div class="dm-alert dm-alert--danger" title={detailsTask.error_message}>
          <CircleAlert size={14} aria-hidden="true" />
          <span class="dm-alert-text">{detailsTask.error_message}</span>
          {#if detailsTask.needs_evaluation && onEvaluateTask}
            <button
              type="button"
              class="dm-alert-copy"
              onclick={() => {
                const t = detailsTask;
                onHideTaskDetails();
                onEvaluateTask(t);
              }}
            >
              Evaluate
            </button>
          {/if}
          <button
            type="button"
            class="dm-alert-copy"
            onclick={() =>
              copyToClipboard(detailsTask.error_message ?? '').then((ok) =>
                ok ? toasts.success('Error copied') : toasts.error('Failed to copy'),
              )}
          >
            Copy
          </button>
        </div>
      {/if}
    </div>
  {/if}

  {#snippet footer()}
    {#if detailsTask}
      <div class="dm-footer">
        <div class="dm-footer-left">
          {#if detailsTask.needs_evaluation && onEvaluateTask}
            <Button
              variant="primary"
              size="sm"
              onclick={() => {
                const t = detailsTask;
                onHideTaskDetails();
                onEvaluateTask(t);
              }}
            >
              <Scale size={14} aria-hidden="true" /> Evaluate
            </Button>
          {/if}
          {#if detailsTask.info_path && onOpenInfo}
            <Button
              variant="ghost"
              size="sm"
              onclick={() => {
                const t = detailsTask;
                onHideTaskDetails();
                onOpenInfo(t);
              }}
            >
              <ExternalLink size={14} aria-hidden="true" /> Open Media Info
            </Button>
          {/if}
          <Button variant="ghost" size="sm" onclick={() => onCopySafeSource(detailsTask)}>
            <Copy size={14} aria-hidden="true" /> Copy Source
          </Button>
        </div>
        <Button variant="secondary" size="sm" onclick={onHideTaskDetails}>Close</Button>
      </div>
    {/if}
  {/snippet}
</Modal>

<!-- Batch Detail Modal (visual-zoned, zero-scroll Obsidian layout) -->
<Modal
  open={!!detailsBatch}
  onClose={onHideBatchDetails}
  maxWidth="740px"
  accent="var(--cui-success)"
  ariaLabel="Batch Download Details"
>
  {#snippet header()}
    {#if detailsBatch}
      {@const bSrc = sourceBadge(detailsBatch.source)}
      <div class="dm-head">
        <button
          type="button"
          class="dm-id-tile dm-id-tile--batch"
          title="Copy full batch ID"
          onclick={() =>
            copyToClipboard(detailsBatch.batchId).then((ok) =>
              ok ? toasts.success('Batch ID copied') : toasts.error('Failed to copy'),
            )}
        >
          <FolderHeart size={18} aria-hidden="true" />
          <span class="mono">{detailsBatch.batchId.substring(0, 8)}</span>
        </button>
        <div class="dm-head-info">
          <h3 class="modal-title dm-title" title={detailsBatch.batchName}>
            {detailsBatch.batchName}
          </h3>
          <div class="dm-badges">
            {#if detailsBatch.hierarchyKind}
              {@const bKind = mediaKindBadge(detailsBatch.hierarchyKind)}
              <Badge tone={bKind.tone} size="xs" text={bKind.label} />
            {/if}
            <Badge tone={bSrc.tone} size="xs" text={bSrc.label} />
            <span class="dm-crumb-pill mono">{formatBatchStructure(detailsBatch)}</span>
          </div>
        </div>
      </div>
    {/if}
    <button class="cui-icon-button" onclick={onHideBatchDetails} aria-label="Close">
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  {#if detailsBatch}
    {@const batchStatus = getBatchStatus(detailsBatch)}
    {@const allDone =
      detailsBatch.completedCount === detailsBatch.totalItems && detailsBatch.totalItems > 0}
    {@const progressClamped = Math.max(0, Math.min(100, detailsBatch.progress || 0))}
    {@const estimatedTime =
      detailsBatch.speed > 0 && detailsBatch.totalSize > detailsBatch.downloaded
        ? Math.ceil((detailsBatch.totalSize - detailsBatch.downloaded) / detailsBatch.speed)
        : 0}
    {@const total = detailsBatch.totalItems}

    <div class="dm-stack">
      <!-- Zone 1: Batch Telemetry Hero -->
      <div class="dm-zone dm-hero" style:--hero-accent={batchStatus.color}>
        <div class="dm-hero-kpis">
          <div class="dm-kpi">
            <span class="dm-kpi-lbl">Status</span>
            <span class="dm-kpi-val dm-kpi-state" style:color={batchStatus.color}>
              <span class="dm-dot" aria-hidden="true"></span>
              {allDone
                ? 'COMPLETED'
                : `${batchStatus.state} · ${detailsBatch.completedCount}/${total}`}
            </span>
            <span class="dm-kpi-sub mono">Created {formatAddedDate(detailsBatch.createdAt)}</span>
          </div>
          <div class="dm-kpi">
            <span class="dm-kpi-lbl">Progress</span>
            <span class="dm-kpi-val mono">{progressClamped.toFixed(1)}%</span>
            <span class="dm-kpi-sub mono">
              {formatBytes(detailsBatch.downloaded)} / {formatBytes(detailsBatch.totalSize)}
            </span>
          </div>
          <div class="dm-kpi">
            <span class="dm-kpi-lbl">Throughput</span>
            <span class="dm-kpi-val mono">
              {detailsBatch.speed > 0
                ? formatSpeed(detailsBatch.speed)
                : allDone
                  ? 'Done'
                  : 'Idle'}
            </span>
            <span class="dm-kpi-sub mono">
              {allDone
                ? 'All files finished'
                : estimatedTime > 0
                  ? `ETA ${formatETA(estimatedTime)}`
                  : 'Waiting'}
            </span>
          </div>
        </div>
        <div class="dm-track" aria-hidden="true">
          <div
            class="dm-track-fill"
            style:width={`${progressClamped}%`}
            style:background={batchStatus.color}
          ></div>
        </div>
      </div>

      <!-- Zone 2: Framed Queue Breakdown -->
      <section class="dm-zone" aria-label="Queue breakdown">
        <div class="dm-zone-head"><span>Queue Breakdown</span></div>
        <div class="dm-stat-cards" role="list">
          <div class="dm-stat-card" role="listitem">
            <span class="dm-stat-ico"><Layers size={14} aria-hidden="true" /></span>
            <span class="dm-stat-num mono">{total}</span>
            <span class="dm-stat-lbl">Total</span>
          </div>
          <div
            class="dm-stat-card"
            class:is-dim={detailsBatch.activeCount === 0}
            style:--stat-tone="var(--cui-primary)"
            role="listitem"
          >
            <span class="dm-stat-ico"><Download size={14} aria-hidden="true" /></span>
            <span class="dm-stat-num mono">{detailsBatch.activeCount}</span>
            <span class="dm-stat-lbl">Active</span>
          </div>
          <div
            class="dm-stat-card"
            class:is-dim={detailsBatch.completedCount === 0}
            style:--stat-tone="var(--cui-success)"
            role="listitem"
          >
            <span class="dm-stat-ico"><CircleCheck size={14} aria-hidden="true" /></span>
            <span class="dm-stat-num mono">{detailsBatch.completedCount}</span>
            <span class="dm-stat-lbl">Done</span>
          </div>
          <div
            class="dm-stat-card"
            class:is-dim={detailsBatch.queuedCount === 0}
            style:--stat-tone="var(--cui-warning)"
            role="listitem"
          >
            <span class="dm-stat-ico"><Clock size={14} aria-hidden="true" /></span>
            <span class="dm-stat-num mono">{detailsBatch.queuedCount}</span>
            <span class="dm-stat-lbl">Queued</span>
          </div>
          <div
            class="dm-stat-card"
            class:is-dim={detailsBatch.pausedCount === 0}
            style:--stat-tone="var(--cui-text-secondary)"
            role="listitem"
          >
            <span class="dm-stat-ico"><CirclePause size={14} aria-hidden="true" /></span>
            <span class="dm-stat-num mono">{detailsBatch.pausedCount}</span>
            <span class="dm-stat-lbl">Paused</span>
          </div>
          <div
            class="dm-stat-card"
            class:is-dim={detailsBatch.failedCount === 0}
            style:--stat-tone="var(--cui-danger)"
            role="listitem"
          >
            <span class="dm-stat-ico"><CircleAlert size={14} aria-hidden="true" /></span>
            <span class="dm-stat-num mono">{detailsBatch.failedCount}</span>
            <span class="dm-stat-lbl">Failed</span>
          </div>
        </div>

        <div class="dm-dist-bar" aria-hidden="true">
          {#if detailsBatch.completedCount > 0}
            <span
              class="dm-dist-seg"
              style:width={`${segPct(detailsBatch.completedCount, total)}%`}
              style:background="var(--cui-success)"
            ></span>
          {/if}
          {#if detailsBatch.activeCount > 0}
            <span
              class="dm-dist-seg"
              style:width={`${segPct(detailsBatch.activeCount, total)}%`}
              style:background="var(--cui-primary)"
            ></span>
          {/if}
          {#if detailsBatch.queuedCount > 0}
            <span
              class="dm-dist-seg"
              style:width={`${segPct(detailsBatch.queuedCount, total)}%`}
              style:background="var(--cui-warning)"
            ></span>
          {/if}
          {#if detailsBatch.pausedCount > 0}
            <span
              class="dm-dist-seg"
              style:width={`${segPct(detailsBatch.pausedCount, total)}%`}
              style:background="var(--cui-text-tertiary)"
            ></span>
          {/if}
          {#if detailsBatch.failedCount > 0}
            <span
              class="dm-dist-seg"
              style:width={`${segPct(detailsBatch.failedCount, total)}%`}
              style:background="var(--cui-danger)"
            ></span>
          {/if}
        </div>
      </section>
    </div>
  {/if}

  {#snippet footer()}
    {#if detailsBatch}
      {@const bSrc = sourceBadge(detailsBatch.source)}
      {@const mediaTarget = resolveBatchMediaInfoPath(detailsBatch)}
      <div class="dm-footer">
        <div class="dm-footer-left">
          <Button
            variant="secondary"
            size="sm"
            onclick={() => onBatchAction('resume', detailsBatch)}
            disabled={detailsBatch.pausedCount === 0 && detailsBatch.queuedCount === 0}
          >
            <Play size={14} aria-hidden="true" /> Resume All
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onclick={() => onBatchAction('pause', detailsBatch)}
            disabled={detailsBatch.activeCount === 0}
          >
            <Pause size={14} aria-hidden="true" /> Pause All
          </Button>
          <Button
            variant="danger"
            size="sm"
            onclick={() => onBatchAction('retry', detailsBatch)}
            disabled={detailsBatch.failedCount === 0}
          >
            <RefreshCw size={14} aria-hidden="true" /> Retry Failed
          </Button>
          {#if mediaTarget && onOpenBatchInfo}
            <Button
              variant="ghost"
              size="sm"
              onclick={() => {
                const g = detailsBatch;
                onHideBatchDetails();
                onOpenBatchInfo(g);
              }}
            >
              <ExternalLink size={14} aria-hidden="true" /> Open Media Info
            </Button>
          {/if}
        </div>
        <Button variant="secondary" size="sm" onclick={onHideBatchDetails}>Close</Button>
      </div>
    {/if}
  {/snippet}
</Modal>

<style>
  /* ── Header Identity Tile ── */
  .dm-head {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 1;
    min-width: 0;
  }

  .dm-id-tile {
    --id-edge: color-mix(in srgb, var(--cui-primary) 36%, var(--cui-line-strong));
    flex: none;
    width: 56px;
    height: 46px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    padding: 4px;
    border: 1px solid var(--id-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-sm);
    background:
      linear-gradient(135deg, var(--id-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--id-edge) 0 5.5px, transparent 5.8px),
      color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
    background-origin: border-box;
    color: var(--cui-primary);
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      filter var(--cui-duration-fast) var(--cui-ease-out);
  }

  .dm-id-tile--batch {
    --id-edge: color-mix(in srgb, var(--cui-success) 38%, var(--cui-line-strong));
    background:
      linear-gradient(135deg, var(--id-edge) 0 5.5px, transparent 5.8px),
      linear-gradient(315deg, var(--id-edge) 0 5.5px, transparent 5.8px),
      color-mix(in srgb, var(--cui-success) 8%, var(--cui-surface-2));
    background-origin: border-box;
    color: var(--cui-success);
  }

  .dm-id-tile span {
    font-size: 0.58rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--cui-text-secondary);
    line-height: 1;
  }

  @media (hover: hover) {
    .dm-id-tile:hover {
      filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 28%, transparent));
    }
    .dm-id-tile--batch:hover {
      filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-success) 28%, transparent));
    }
  }

  .dm-id-tile:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 2px;
  }

  .dm-head-info {
    display: flex;
    flex-direction: column;
    gap: 5px;
    flex: 1;
    min-width: 0;
  }

  .dm-title {
    margin: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dm-badges {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }

  .dm-crumb-pill {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 7px;
    max-width: 280px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-surface-2);
    font-size: 0.66rem;
    font-weight: 600;
    color: var(--cui-text-secondary);
  }

  /* ── Framed Visual Zones ── */
  .dm-stack {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .dm-zone {
    --z-edge: var(--cui-line-strong);
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px 16px;
    border: 1px solid var(--z-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-md);
    background:
      linear-gradient(135deg, var(--z-edge) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--z-edge) 0 7px, transparent 7.3px),
      color-mix(in srgb, var(--cui-surface-2) 82%, var(--cui-surface-1) 18%);
    background-origin: border-box;
    min-width: 0;
  }

  .dm-zone-head {
    display: flex;
    align-items: center;
    gap: 10px;
    font: 800 0.64rem / 1 var(--cui-font-mono);
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--cui-primary);
  }

  .dm-zone-head::after {
    content: '';
    flex: 1;
    height: 1px;
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--cui-primary) 34%, transparent),
      transparent
    );
  }

  /* ── Zone 1: Telemetry Hero ── */
  .dm-hero {
    --hero-accent: var(--cui-primary);
    --z-edge: color-mix(in srgb, var(--hero-accent) 34%, var(--cui-line-strong));
    background:
      radial-gradient(
        100% 140% at 0% 0%,
        color-mix(in srgb, var(--hero-accent) 12%, transparent),
        transparent 58%
      ),
      linear-gradient(135deg, var(--z-edge) 0 7px, transparent 7.3px),
      linear-gradient(315deg, var(--z-edge) 0 7px, transparent 7.3px),
      color-mix(in srgb, var(--cui-surface-2) 86%, var(--cui-surface-3) 14%);
    background-origin: border-box;
    gap: 12px;
  }

  .dm-hero-kpis {
    display: grid;
    grid-template-columns: 1.2fr 1fr 1fr;
    gap: 0;
  }

  .dm-kpi {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    padding-inline: 14px;
  }

  .dm-kpi:first-child {
    padding-inline-start: 0;
  }

  .dm-kpi:last-child {
    padding-inline-end: 0;
  }

  .dm-kpi + .dm-kpi {
    border-inline-start: 1px solid color-mix(in srgb, var(--cui-line-strong) 75%, transparent);
  }

  .dm-kpi-lbl {
    font: 700 0.62rem / 1 var(--cui-font-mono);
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .dm-kpi-val {
    font-size: 1.15rem;
    font-weight: 800;
    line-height: 1.2;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dm-kpi-state {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-family: var(--cui-font-mono);
    font-size: 1rem;
    letter-spacing: 0.03em;
  }

  .dm-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
    background: currentColor;
    box-shadow: 0 0 8px currentColor;
  }

  .dm-kpi-sub {
    font-size: 0.7rem;
    color: var(--cui-text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dm-track {
    height: 6px;
    width: 100%;
    background: color-mix(in srgb, var(--cui-surface-0) 65%, var(--cui-surface-3));
    overflow: hidden;
  }

  .dm-track-fill {
    height: 100%;
    box-shadow: 0 0 10px color-mix(in srgb, var(--hero-accent) 45%, transparent);
    transition: width var(--cui-duration-base) var(--cui-ease-out);
  }

  /* ── Zone 2 (Task): 2-Column Split Zones ── */
  .dm-zones-2col {
    display: grid;
    grid-template-columns: 1fr 1.12fr;
    gap: 12px;
  }

  .dm-mini-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px 12px;
  }

  .dm-mini {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }

  .dm-mini-icon {
    flex: none;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-surface-1);
    color: var(--cui-primary);
  }

  .dm-mini-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .dm-mini-lbl {
    font: 700 0.58rem / 1 var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .dm-mini-val {
    font-size: 0.75rem;
    font-weight: 650;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dm-nodes {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .dm-node {
    --n-edge: var(--cui-line);
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--n-edge);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background:
      linear-gradient(135deg, var(--n-edge) 0 4px, transparent 4.3px),
      linear-gradient(315deg, var(--n-edge) 0 4px, transparent 4.3px),
      var(--cui-surface-1);
    background-origin: border-box;
    min-width: 0;
    transition: border-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  @media (hover: hover) {
    .dm-node:hover {
      --n-edge: color-mix(in srgb, var(--cui-primary) 34%, var(--cui-line-strong));
    }
  }

  .dm-node-icon {
    flex: none;
    display: inline-flex;
    color: var(--cui-primary);
  }

  .dm-node-copy {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .dm-node-lbl {
    font: 700 0.58rem / 1 var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .dm-node-val {
    font-size: 0.72rem;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dm-node-val.is-muted {
    color: var(--cui-text-tertiary);
  }

  .dm-copy-btn {
    flex: none;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      border-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  @media (hover: hover) {
    .dm-copy-btn:hover {
      color: var(--cui-primary);
      border-color: var(--cui-primary);
    }
  }

  .dm-copy-btn:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: 2px;
  }

  /* ── Zone 2 (Batch): Visual Stat Cards + Distribution Bar ── */
  .dm-stat-cards {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 8px;
  }

  .dm-stat-card {
    --stat-tone: var(--cui-text-primary);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    padding: 10px 6px;
    border: 1px solid color-mix(in srgb, var(--stat-tone) 24%, var(--cui-line));
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: color-mix(in srgb, var(--stat-tone) 6%, var(--cui-surface-1));
    transition: opacity var(--cui-duration-fast) var(--cui-ease-out);
  }

  .dm-stat-card.is-dim {
    opacity: 0.4;
    border-color: var(--cui-line);
    background: var(--cui-surface-1);
  }

  .dm-stat-ico {
    display: inline-flex;
    color: var(--stat-tone);
  }

  .dm-stat-num {
    font-size: 1.25rem;
    font-weight: 800;
    line-height: 1.1;
    color: var(--stat-tone);
  }

  .dm-stat-lbl {
    font: 700 0.58rem / 1 var(--cui-font-mono);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--cui-text-tertiary);
  }

  .dm-dist-bar {
    display: flex;
    gap: 2px;
    height: 5px;
    width: 100%;
    background: color-mix(in srgb, var(--cui-surface-0) 65%, var(--cui-surface-3));
    overflow: hidden;
  }

  .dm-dist-seg {
    height: 100%;
    min-width: 4px;
    transition: width var(--cui-duration-base) var(--cui-ease-out);
  }

  /* ── Zone 3: Conditional Alerts ── */
  .dm-alert {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 9px 12px;
    border: 1px solid var(--cui-line);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    font-size: 0.74rem;
    line-height: 1.35;
  }

  .dm-alert--warn {
    border-color: color-mix(in srgb, var(--cui-warning) 42%, transparent);
    background: color-mix(in srgb, var(--cui-warning) 8%, var(--cui-surface-1));
    color: var(--cui-text-secondary);
  }

  .dm-alert--warn :global(svg) {
    flex: none;
    color: var(--cui-warning);
  }

  .dm-alert--danger {
    border-color: var(--cui-tone-danger-border);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
  }

  .dm-alert--danger :global(svg) {
    flex: none;
  }

  .dm-alert-text {
    flex: 1;
    min-width: 0;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }

  .dm-alert-copy {
    flex: none;
    padding: 3px 8px;
    border: 1px solid var(--cui-tone-danger-border);
    border-radius: 0;
    clip-path: var(--cui-chamfer-xs);
    background: transparent;
    color: inherit;
    font: 700 0.66rem / 1.2 var(--cui-font-mono);
    cursor: pointer;
  }

  /* ── BitTorrent Swarm Inspector ── */
  .dm-bt-zone {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .dm-bt-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }

  .dm-bt-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font: 700 0.72rem / 1.2 var(--cui-font-mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-primary);
  }

  .dm-bt-tag {
    padding: 1px 6px;
    font-size: 0.62rem;
    border: 1px solid var(--cui-line-strong);
    color: var(--cui-text-secondary);
  }

  .dm-bt-tag--warn {
    border-color: var(--cui-tone-warning-border);
    color: var(--cui-tone-warning-fg);
  }

  .dm-bt-tag--ok {
    border-color: var(--cui-tone-success-border);
    color: var(--cui-tone-success-fg);
  }

  .dm-bt-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .dm-bt-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 8px;
    border: 1px solid var(--cui-line-strong);
    background: transparent;
    color: var(--cui-text-secondary);
    font: 600 0.68rem / 1.2 var(--cui-font-mono);
    cursor: pointer;
  }

  .dm-bt-btn:hover:not(:disabled) {
    border-color: var(--cui-primary);
    color: var(--cui-text-primary);
  }

  .dm-bt-btn:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .dm-bt-btn--primary {
    border-color: color-mix(in srgb, var(--cui-primary) 55%, var(--cui-line));
    color: var(--cui-primary);
  }

  .dm-bt-btn--danger {
    border-color: var(--cui-tone-danger-border);
    color: var(--cui-tone-danger-fg);
  }

  .dm-bt-stats {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 12px;
    font-size: 0.72rem;
    color: var(--cui-text-primary);
  }

  .dm-bt-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .dm-bt-lbl {
    font-size: 0.62rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--cui-text-muted);
  }

  .dm-bt-trackers {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .dm-bt-tracker-list {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
  }

  .dm-bt-tracker {
    font-size: 0.68rem;
    color: var(--cui-text-secondary);
    overflow-wrap: anywhere;
  }

  .dm-bt-peers-wrap {
    max-height: 180px;
    overflow: auto;
    border-top: 1px solid var(--cui-line);
    padding-top: 6px;
  }

  .dm-bt-peers {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.68rem;
  }

  .dm-bt-peers th,
  .dm-bt-peers td {
    padding: 4px 6px;
    text-align: left;
    border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 65%, transparent);
    white-space: nowrap;
  }

  .dm-bt-peers th {
    font-size: 0.62rem;
    text-transform: uppercase;
    color: var(--cui-text-muted);
  }

  .dm-bt-client {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dm-bt-dir {
    padding: 1px 5px;
    font-size: 0.6rem;
    border: 1px solid var(--cui-line-strong);
    color: var(--cui-text-muted);
  }

  .dm-bt-dir--in {
    border-color: color-mix(in srgb, var(--cui-primary) 65%, transparent);
    color: var(--cui-primary);
  }

  .dm-bt-note {
    margin: 0;
    font-size: 0.72rem;
    color: var(--cui-text-muted);
  }

  .dm-bt-note--err {
    color: var(--cui-tone-danger-fg);
  }

  /* ── Footer ── */
  .dm-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    width: 100%;
  }

  .dm-footer-left {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .mono {
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 660px) {
    .dm-hero-kpis {
      grid-template-columns: 1fr;
      gap: 10px;
    }
    .dm-kpi {
      padding-inline: 0;
    }
    .dm-kpi + .dm-kpi {
      border-inline-start: 0;
      border-top: 1px solid var(--cui-line);
      padding-top: 8px;
    }
    .dm-zones-2col {
      grid-template-columns: 1fr;
    }
    .dm-stat-cards {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .dm-id-tile,
    .dm-track-fill,
    .dm-dist-seg,
    .dm-node,
    .dm-copy-btn,
    .dm-stat-card {
      transition: none;
    }
  }
</style>
