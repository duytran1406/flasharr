<script lang="ts">
  import {
    CheckCircle2,
    Clock,
    Download,
    FileText,
    Loader2,
    RefreshCw,
    Sparkles,
    ThumbsUp,
  } from 'lucide-svelte';
  import { Button } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import {
    approveDubbingTitleSubtitle,
    downloadJobArchivedViSrt,
    evolveDubbingTitle,
    fetchDubbingTitleSubtitles,
    formatDubbingApiError,
    type TitleEvolveResult,
    type TitleSubtitleArchiveItem,
  } from '$lib/api/dubbing';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    scopeKey: string | null;
    items?: TitleSubtitleArchiveItem[] | null;
    loading?: boolean;
    readOnly?: boolean;
    onUpdated?: () => void;
    onEvolved?: (res: TitleEvolveResult) => void;
  }

  let {
    scopeKey,
    items = null,
    loading = false,
    readOnly = false,
    onUpdated,
    onEvolved,
  }: Props = $props();

  const ORIGIN_OPTIONS = [
    { value: 'all', label: 'Tất cả nguồn' },
    { value: 'local_sidecar', label: 'Local' },
    { value: 'flasharr', label: 'Flasharr' },
    { value: 'dub_generated', label: 'Dub Generated' },
    { value: 'sub_generated', label: 'Sub Generated' },
  ];

  let localItems = $state<TitleSubtitleArchiveItem[]>([]);
  let fetching = $state(false);
  let errorMsg = $state<string | null>(null);
  let originFilter = $state('all');
  let approvingId = $state<number | null>(null);
  let downloadingId = $state<number | null>(null);
  let evolving = $state(false);
  let lastEvolveMsg = $state<string | null>(null);

  const displayItems = $derived(items ?? localItems);
  const filteredItems = $derived(
    originFilter === 'all'
      ? displayItems
      : displayItems.filter((item) => String(item.origin ?? '').toLowerCase() === originFilter),
  );
  const isBusy = $derived(loading || fetching);

  async function loadSubtitles() {
    if (!scopeKey) return;
    fetching = true;
    errorMsg = null;
    try {
      const res = await fetchDubbingTitleSubtitles(scopeKey);
      localItems = Array.isArray(res.subtitles) ? res.subtitles : [];
    } catch (err) {
      errorMsg = formatDubbingApiError(err, 'Không thể tải danh sách SRT lưu trữ.');
    } finally {
      fetching = false;
    }
  }

  $effect(() => {
    if (scopeKey && items === null) {
      void loadSubtitles();
    }
  });

  function originLabel(origin: string): string {
    switch (origin.toLowerCase()) {
      case 'local_sidecar':
        return 'Local';
      case 'flasharr':
        return 'Flasharr';
      case 'dub_generated':
        return 'Dub Generated';
      case 'sub_generated':
        return 'Sub Generated';
      default:
        return origin || 'Archive';
    }
  }

  function basename(p: string | null | undefined): string {
    if (!p) return '-';
    const parts = p.split(/[/\\]/);
    return parts[parts.length - 1] || p;
  }

  async function handleToggleApprove(item: TitleSubtitleArchiveItem) {
    if (!scopeKey || readOnly || approvingId !== null) return;
    approvingId = item.id;
    const nextApproved = !Boolean(item.approved_by_user);
    try {
      await approveDubbingTitleSubtitle(scopeKey, item.id, {
        approved: nextApproved,
        evolve_now: false,
      });
      localItems = localItems.map((row) =>
        row.id === item.id ? { ...row, approved_by_user: nextApproved } : row,
      );
      toasts.success(
        nextApproved
          ? 'Đã duyệt SRT cho Series Bible (Approved ✓).'
          : 'Đã bỏ duyệt SRT khỏi nguồn học Bible.',
      );
      onUpdated?.();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Không thể cập nhật trạng thái duyệt SRT.'));
    } finally {
      approvingId = null;
    }
  }

  async function handleDownload(item: TitleSubtitleArchiveItem) {
    if (!item.job_id || downloadingId !== null) return;
    downloadingId = item.id;
    try {
      const ep = item.episode_key ? `${item.episode_key}.vi.srt` : `${item.job_id}.vi.srt`;
      await downloadJobArchivedViSrt(item.job_id, ep);
      toasts.success(`Đã tải ${ep}`);
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Không tìm thấy file VI SRT lưu trữ cho job này.'));
    } finally {
      downloadingId = null;
    }
  }

  async function handleEvolveFromSubs() {
    if (!scopeKey || readOnly || evolving) return;
    evolving = true;
    lastEvolveMsg = null;
    try {
      const res = await evolveDubbingTitle(scopeKey, {
        use_flasharr: true,
        include_approved_generated: true,
      });
      const mined = res.mined_count ?? 0;
      lastEvolveMsg = res.cooldown_active
        ? 'Bible đang trong thời gian cooldown.'
        : `Đã cập nhật Bible từ ${mined} phụ đề VI.`;
      toasts.success(lastEvolveMsg);
      if (items === null) {
        await loadSubtitles();
      }
      onUpdated?.();
      onEvolved?.(res);
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Evolve Bible từ phụ đề thất bại.'));
    } finally {
      evolving = false;
    }
  }
</script>

<section class="archive-panel" data-testid="title-subtitle-archive-panel">
  <div class="archive-toolbar">
    <div class="toolbar-left">
      <div class="origin-filter">
        <LucianSelect
          ariaLabel="Lọc theo nguồn phụ đề"
          compact
          options={ORIGIN_OPTIONS}
          value={originFilter}
          onchange={(next) => (originFilter = next)}
        />
      </div>
      <span class="archive-count mono">{filteredItems.length} SRT</span>
    </div>

    <div class="toolbar-right">
      <Button
        variant="ghost"
        size="sm"
        disabled={isBusy || !scopeKey}
        onclick={() => (items === null ? void loadSubtitles() : onUpdated?.())}
      >
        <RefreshCw size={13} aria-hidden="true" /> Refresh
      </Button>
      {#if !readOnly}
        <Button
          variant="primary"
          size="sm"
          loading={evolving}
          disabled={!scopeKey}
          onclick={handleEvolveFromSubs}
        >
          <Sparkles size={13} aria-hidden="true" /> Evolve from Subs
        </Button>
      {/if}
    </div>
  </div>

  {#if lastEvolveMsg}
    <div class="archive-notice" role="status" aria-live="polite">
      <CheckCircle2 size={14} aria-hidden="true" />
      <span>{lastEvolveMsg}</span>
    </div>
  {/if}

  {#if errorMsg}
    <div class="archive-error" role="alert">{errorMsg}</div>
  {/if}

  {#if isBusy && displayItems.length === 0}
    <div class="archive-empty">
      <Loader2 size={18} class="spin" aria-hidden="true" />
      <span>Đang tải kho SRT lưu trữ…</span>
    </div>
  {:else if filteredItems.length === 0}
    <div class="archive-empty">
      <FileText size={22} aria-hidden="true" />
      <span>Chưa có phụ đề nào trong kho lưu trữ Dubarr cho title này.</span>
    </div>
  {:else}
    <div class="archive-list">
      {#each filteredItems as item (item.id)}
        {@const isMined = Boolean(item.mined_into_bible)}
        {@const isApproved = Boolean(item.approved_by_user)}
        <div class="archive-row" data-testid={`archive-row-${item.id}`}>
          <div class="row-info">
            <div class="row-tags">
              <span class="tag tag-origin">{originLabel(String(item.origin ?? ''))}</span>
              <span class="tag tag-lang">{String(item.lang ?? 'vi').toUpperCase()}</span>
              {#if item.episode_key}
                <span class="tag tag-ep mono">{item.episode_key}</span>
              {/if}
              {#if isMined}
                <span class="tag tag-mined">
                  <CheckCircle2 size={11} aria-hidden="true" /> Mined ✓
                </span>
              {:else}
                <span class="tag tag-pending">
                  <Clock size={11} aria-hidden="true" /> Pending
                </span>
              {/if}
              {#if isApproved}
                <span class="tag tag-approved">Approved ✓</span>
              {/if}
            </div>
            <div class="row-file" title={item.file_path}>
              {basename(item.file_path)}
              {#if typeof item.cue_count === 'number' && item.cue_count > 0}
                <span class="row-cues mono">· {item.cue_count} cues</span>
              {/if}
            </div>
          </div>

          <div class="row-actions">
            {#if !readOnly}
              <Button
                variant={isApproved ? 'primary' : 'ghost'}
                size="sm"
                loading={approvingId === item.id}
                disabled={approvingId !== null && approvingId !== item.id}
                onclick={() => void handleToggleApprove(item)}
              >
                <ThumbsUp size={13} aria-hidden="true" />
                {isApproved ? 'Approved ✓' : 'Approve SRT for Bible'}
              </Button>
            {/if}

            <Button
              variant="ghost"
              size="sm"
              loading={downloadingId === item.id}
              disabled={!item.job_id || (downloadingId !== null && downloadingId !== item.id)}
              title={item.job_id
                ? 'Tải file .vi.srt lưu trữ từ Dubarr'
                : 'Chỉ khả dụng cho phụ đề gắn với Dubarr job'}
              onclick={() => void handleDownload(item)}
            >
              <Download size={13} aria-hidden="true" /> .srt
            </Button>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .archive-panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .archive-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
  }

  .toolbar-left,
  .toolbar-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .origin-filter {
    min-width: 170px;
  }

  .archive-count {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .archive-notice {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 40%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 8%, var(--cui-surface-2));
    font-size: var(--cui-text-xs);
    color: var(--cui-primary);
  }

  .archive-error {
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--cui-danger) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-2));
    font-size: var(--cui-text-xs);
    color: var(--cui-danger);
  }

  .archive-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 28px 16px;
    border: 1px dashed var(--cui-line);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-align: center;
  }

  .archive-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .archive-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 11px 14px;
    border: 1px solid color-mix(in srgb, var(--cui-line) 85%, transparent);
    border-radius: var(--cui-radius-md, 8px);
    background: var(--cui-surface-2);
    transition: border-color 0.16s ease, background-color 0.16s ease;
  }

  .archive-row:hover {
    border-color: var(--cui-line-strong);
    background: color-mix(in srgb, var(--cui-surface-3) 75%, var(--cui-surface-2));
  }

  .row-info {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    flex: 1;
  }

  .row-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }

  .tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 7px;
    border-radius: var(--cui-radius-sm, 4px);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    font-size: 11px;
    font-weight: 600;
    color: var(--cui-text-secondary);
  }

  .tag-origin {
    color: var(--cui-text-primary);
  }

  .tag-lang {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-line));
  }

  .tag-mined {
    color: var(--cui-success);
    border-color: color-mix(in srgb, var(--cui-success) 40%, var(--cui-line));
  }

  .tag-pending {
    color: var(--cui-warning);
    border-color: color-mix(in srgb, var(--cui-warning) 40%, var(--cui-line));
  }

  .tag-approved {
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 14%, var(--cui-surface-1));
    border-color: var(--cui-primary);
  }

  .row-file {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .row-cues {
    color: var(--cui-text-tertiary);
    margin-left: 4px;
  }

  .row-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
</style>
