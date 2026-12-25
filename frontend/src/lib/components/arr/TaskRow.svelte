<script lang="ts">
  import { Clock, Hourglass, Info, Play, Radar, RefreshCw, Rss, Search } from 'lucide-svelte';
  /**
   * Compact Sonarr/Radarr Scheduled Task Row (`TaskRow.svelte`).
   * Keeps table rows crisp (title + scope badge + cadence + relative times + Run Now)
   * while exposing full plain-English job summary & timestamps inside `<Modal>`.
   */
  import { Badge, Button, CuiTableCell, type CuiTableCellMenuItem } from '@media-set/core-ui';
  import { formatExactTimestamp, formatRelativeFuture, formatRelativeTime } from './arrOpsHelpers';

  export interface TaskRowModel {
    displayKey: string;
    wireName: string;
    title: string;
    scope: string;
    summary: string;
    interval: string;
    lastExecution: number | null;
    nextExecution: number | null;
  }

  interface Props {
    job: TaskRowModel;
    running?: boolean;
    onRun: (wireName: string) => void;
    onInspect?: (job: TaskRowModel) => void;
  }

  let { job, running = false, onRun, onInspect }: Props = $props();

  const JOB_ICONS: Record<string, typeof Clock> = {
    release_gates: Hourglass,
    rss_sync: Rss,
    wanted_search: Search,
    metadata_refresh: RefreshCw,
    library_rescan: Radar,
  };

  function humanizeScope(raw: string): string {
    return raw
      .replace(/Fshare FTS5/gi, 'Catalogs')
      .replace(/Root Folders \+ MediaProbe/gi, 'Library Folders + File Check')
      .replace(/MediaProbe/gi, 'File Check');
  }

  function humanizeSummary(raw: string): string {
    return raw
      .replace(/Fshare FTS5 catalog deltas/gi, 'Fshare catalog updates')
      .replace(/in the embedded SQLite catalog/gi, 'in your library catalog')
      .replace(/root folders/gi, 'library folders');
  }

  const JobIcon = $derived(JOB_ICONS[job.displayKey] ?? Clock);
  const scopeLabel = $derived(humanizeScope(job.scope));
  const summaryText = $derived(humanizeSummary(job.summary));
  const cadenceLabel = $derived(
    job.interval.toLowerCase().startsWith('every') || job.interval.toLowerCase() === 'on demand'
      ? job.interval
      : `Every ${job.interval}`,
  );
  const exactLast = $derived(formatExactTimestamp(job.lastExecution));
  const exactNext = $derived(formatExactTimestamp(job.nextExecution));

  const statusColor = $derived.by(() => {
    if (running) return 'var(--cui-primary)';
    if (job.lastExecution !== null) return 'var(--cui-success)';
    return 'var(--cui-text-tertiary)';
  });

  const menuItems = $derived.by<CuiTableCellMenuItem[]>(() => {
    const list: CuiTableCellMenuItem[] = [];
    if (onInspect) {
      list.push({
        id: 'inspect',
        label: 'Inspect task',
        onSelect: () => onInspect(job),
      });
    }
    list.push({
      id: 'run',
      label: running ? 'Running…' : 'Run Now',
      tone: 'primary',
      disabled: running,
      separatorBefore: list.length > 0,
      onSelect: () => onRun(job.wireName),
    });
    return list;
  });
</script>

<CuiTableCell
  {statusColor}
  statusLabel={running ? 'Running' : job.lastExecution !== null ? 'Ready' : 'Idle'}
  leadClass="cell-job"
  menuLabel={job.title}
  {menuItems}
>
  {#snippet banner()}
    <div class="job-icon-box">
      <JobIcon size={18} aria-hidden="true" />
    </div>
  {/snippet}

  {#snippet lead()}
    <div class="job-copy">
      <div class="job-header">
        <span class="job-title">{job.title}</span>
        <Badge variant="grey" size="xs">{scopeLabel}</Badge>
      </div>
      <p class="job-summary" title={summaryText}>{summaryText}</p>
    </div>
  {/snippet}

  {#snippet cells()}
    <td>
      <span class="cadence-badge">{cadenceLabel}</span>
    </td>

    <td class="cell-time" title={exactLast}>
      <span class="ts-sub" class:executed={job.lastExecution !== null}>
        {formatRelativeTime(job.lastExecution)}
      </span>
      <span class="ts-main">{job.lastExecution !== null ? exactLast : '-'}</span>
    </td>

    <td class="cell-time" title={exactNext}>
      <span class="ts-sub next">{formatRelativeFuture(job.nextExecution)}</span>
      <span class="ts-main">{job.nextExecution !== null ? exactNext : '-'}</span>
    </td>

    <td class="cell-actions">
      <div class="actions">
        {#if onInspect}
          <button
            type="button"
            class="cui-icon-button icon-btn"
            aria-label={`Inspect ${job.title}`}
            title="Inspect task details"
            onclick={() => onInspect(job)}
          >
            <Info size={16} aria-hidden="true" />
          </button>
        {/if}
        <Button variant="primary" size="sm" loading={running} onclick={() => onRun(job.wireName)}
          ><Play size={16} aria-hidden="true" />
          {running ? 'Running…' : 'Run Now'}
        </Button>
      </div>
    </td>
  {/snippet}
</CuiTableCell>
