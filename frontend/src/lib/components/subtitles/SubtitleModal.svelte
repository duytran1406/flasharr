<script lang="ts">
  import {
    Captions,
    CaptionsOff,
    CircleAlert,
    CircleCheck,
    Download,
    FileX,
    Info,
    ListPlus,
    Lock,
    Search,
    Sparkles,
    TextSearch,
    TriangleAlert,
    X,
  } from 'lucide-svelte';
  import { untrack } from 'svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { formatDiskSize } from '$lib/stores/arr';
  import {
    formatProviderName,
    normalizeSubtitleLang,
    subtitleCandidateKey,
    subtitlesStore,
    summarizeMediaTracks,
    type SubtitleCandidateDto,
    type SubtitleEnsureOutcomeDto,
  } from '$lib/stores/subtitles.svelte';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    open: boolean;
    onClose: () => void;
    title: string;
    fileId?: number | null;
    movieId?: number | null;
    tmdbId?: number | null;
    seriesId?: number | null;
    season?: number | null;
    episode?: number | null;
    hasFile?: boolean;
  }

  let {
    open,
    onClose,
    title,
    fileId = null,
    movieId = null,
    tmdbId = null,
    seriesId = null,
    season = null,
    episode = null,
    hasFile = false,
  }: Props = $props();

  type LangFilter = 'both' | 'vi' | 'en';

  let langFilter = $state<LangFilter>('both');
  let includeHi = $state(false);
  let forceAuto = $state(false);
  let activeProvider = $state<string>('all');
  let lastOpenedTarget = '';

  const validFileId = $derived(fileId != null && fileId > 0 ? fileId : null);
  const validMovieId = $derived(movieId != null && movieId > 0 ? movieId : null);
  const validSeriesId = $derived(seriesId != null && seriesId > 0 ? seriesId : null);
  const canSearch = $derived(
    validFileId !== null || validMovieId !== null || validSeriesId !== null,
  );

  const selectedLanguages = $derived<string[]>(langFilter === 'both' ? ['vi', 'en'] : [langFilter]);

  const tracks = $derived(subtitlesStore.getFileTracks(validFileId));
  const tracksLoading = $derived(subtitlesStore.isFileLoading(validFileId));
  const summary = $derived(summarizeMediaTracks(tracks));
  const autoFetching = $derived(subtitlesStore.isAutoFetching(validFileId));
  const autoFetchError = $derived(subtitlesStore.getAutoFetchError(validFileId));
  const autoOutcomes = $derived(subtitlesStore.getAutoOutcomes(validFileId));

  const providerCounts = $derived.by(() => {
    const counts: Record<string, number> = {};
    for (const c of subtitlesStore.candidates) {
      const key = c.provider.trim().toLowerCase();
      counts[key] = (counts[key] ?? 0) + 1;
    }
    return Object.entries(counts).sort((a, b) => b[1] - a[1]);
  });

  const filteredCandidates = $derived.by(() => {
    return subtitlesStore.candidates.filter((c) => {
      if (activeProvider !== 'all' && c.provider.trim().toLowerCase() !== activeProvider) {
        return false;
      }
      const normLang = normalizeSubtitleLang(c.language) ?? c.language.toLowerCase();
      if (langFilter !== 'both' && normLang !== langFilter) {
        return false;
      }
      return true;
    });
  });

  $effect(() => {
    if (!open) {
      lastOpenedTarget = '';
      return;
    }
    const id = validFileId;
    const targetKey = `${id ?? 'none'}:${validMovieId ?? 'none'}:${validSeriesId ?? 'none'}:${season ?? 's'}:${episode ?? 'e'}`;
    if (targetKey !== lastOpenedTarget) {
      lastOpenedTarget = targetKey;
      untrack(() => {
        activeProvider = 'all';
        subtitlesStore.clearSearchState();
        if (id !== null) {
          void subtitlesStore.loadFileTracks(id);
        }
      });
    }
  });

  function formatEpisodeCode(s: number | null, e: number | null): string | null {
    if (s == null || e == null) return null;
    return `S${String(s).padStart(2, '0')}E${String(e).padStart(2, '0')}`;
  }

  function basename(filePath: string | null | undefined): string {
    if (!filePath) return '-';
    const parts = filePath.split(/[/\\]/);
    return parts[parts.length - 1] || filePath;
  }

  function outcomeLabel(outcome: SubtitleEnsureOutcomeDto): string {
    switch (outcome.status) {
      case 'already_embedded':
        return 'AlreadyEmbedded';
      case 'already_sidecar':
        return 'AlreadySidecar';
      case 'downloaded':
        return 'Downloaded';
      case 'missing':
        return 'Missing';
    }
  }

  function outcomeDescription(outcome: SubtitleEnsureOutcomeDto): string {
    switch (outcome.status) {
      case 'already_embedded':
        return 'Satisfied by embedded container subtitle stream';
      case 'already_sidecar':
        return `${outcome.format.toUpperCase()} sidecar verified · ${basename(outcome.path)}`;
      case 'downloaded':
        return `${outcome.format.toUpperCase()} via ${formatProviderName(outcome.provider)} (score ${outcome.score}) · ${basename(outcome.path)}`;
      case 'missing':
        return 'No candidate met automatic score threshold - run Interactive Search below';
    }
  }

  function scoreTierClass(score: number): string {
    if (score >= 250) return 'score-elite';
    if (score >= 140) return 'score-optimal';
    return 'score-suboptimal';
  }

  function scoreBreakdownTooltip(candidate: SubtitleCandidateDto): string {
    const b = candidate.breakdown;
    const parts: string[] = [];
    if (b.hash_bonus !== 0) parts.push(`Hash ${b.hash_bonus > 0 ? '+' : ''}${b.hash_bonus}`);
    if (b.episode_bonus !== 0)
      parts.push(`Episode ${b.episode_bonus > 0 ? '+' : ''}${b.episode_bonus}`);
    if (b.release_overlap_bonus !== 0)
      parts.push(`Release ${b.release_overlap_bonus > 0 ? '+' : ''}${b.release_overlap_bonus}`);
    if (b.format_bonus !== 0)
      parts.push(`Format ${b.format_bonus > 0 ? '+' : ''}${b.format_bonus}`);
    if (b.hearing_impaired_adjustment !== 0)
      parts.push(
        `HI ${b.hearing_impaired_adjustment > 0 ? '+' : ''}${b.hearing_impaired_adjustment}`,
      );
    if (b.forced_penalty !== 0)
      parts.push(`Forced ${b.forced_penalty > 0 ? '+' : ''}${b.forced_penalty}`);
    if (b.popularity_bonus !== 0)
      parts.push(`Popularity ${b.popularity_bonus > 0 ? '+' : ''}${b.popularity_bonus}`);
    return parts.length > 0 ? parts.join(' · ') : `Total score: ${candidate.score}`;
  }

  async function handleAutoFetch() {
    if (validFileId === null) return;
    const outcomes = await subtitlesStore.autoFetchForFile(validFileId, {
      languages: ['vi', 'en'],
      include_hearing_impaired: includeHi,
      force: forceAuto,
    });
    if (!outcomes) {
      toasts.error(subtitlesStore.getAutoFetchError(validFileId) ?? 'Auto-fetch failed');
      return;
    }
    const downloadedCount = outcomes.filter((o) => o.status === 'downloaded').length;
    const satisfiedCount = outcomes.filter((o) => o.status !== 'missing').length;
    if (downloadedCount > 0) {
      toasts.success(`Downloaded ${downloadedCount} subtitle sidecar(s)`);
    } else if (satisfiedCount === outcomes.length) {
      toasts.info('VI and EN subtitles are already present');
    } else {
      toasts.info('Auto-fetch completed - check per-language outcomes below');
    }
  }

  async function handleSearch() {
    if (!canSearch) return;
    activeProvider = 'all';
    await subtitlesStore.searchSubtitles({
      file_id: validFileId,
      movie_id: validFileId === null ? validMovieId : null,
      series_id: validFileId === null && validMovieId === null ? validSeriesId : null,
      season: season ?? null,
      episode: episode ?? null,
      languages: selectedLanguages,
      include_hearing_impaired: includeHi,
    });
  }

  async function handleDownload(candidate: SubtitleCandidateDto) {
    if (validFileId === null) return;
    const record = await subtitlesStore.downloadCandidate(validFileId, candidate);
    if (record) {
      const langUpper = (normalizeSubtitleLang(record.language) ?? record.language).toUpperCase();
      toasts.success(
        `Saved ${langUpper} .${record.format.toLowerCase()} sidecar via ${formatProviderName(candidate.provider)}`,
      );
    } else if (subtitlesStore.downloadError) {
      toasts.error(subtitlesStore.downloadError);
    }
  }

  const epCode = $derived(formatEpisodeCode(season, episode));
</script>

<Modal
  {open}
  {onClose}
  maxWidth="940px"
  accent="var(--cui-primary)"
  ariaLabel={`Subtitles manager for ${title}`}
>
  {#snippet header()}
    <div class="header-main">
      <div class="header-title-row">
        <Captions class="header-icon" size={20} aria-hidden="true" />
        <h2 class="modal-title">{title}</h2>
      </div>
      <div class="header-telemetry">
        {#if validFileId !== null}
          <Badge variant="default" size="xs">FILE #{validFileId}</Badge>
        {:else if validMovieId !== null}
          <Badge variant="default" size="xs">MOVIE #{validMovieId}</Badge>
        {:else if validSeriesId !== null}
          <Badge variant="default" size="xs">SERIES #{validSeriesId}</Badge>
        {/if}
        {#if epCode}
          <Badge variant="episode" size="xs">{epCode}</Badge>
        {/if}
        {#if tmdbId}
          <Badge variant="default" size="xs">TMDB #{tmdbId}</Badge>
        {/if}
        {#if tracks?.quality_name}
          <Badge variant="quality" size="xs">{tracks.quality_name}</Badge>
        {/if}
        {#if tracks && tracks.size_bytes > 0}
          <Badge variant="default" size="xs">{formatDiskSize(tracks.size_bytes)}</Badge>
        {/if}
      </div>
    </div>
    <button type="button" class="close-btn" onclick={onClose} aria-label="Close subtitle manager">
      <X size={20} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="subtitle-modal-content">
    {#if validFileId !== null}
      <!-- Probed Stream & Stored Subtitle Inventory -->
      <section class="inventory-panel">
        <div class="panel-top">
          <h3 class="panel-heading">Probed Media Streams &amp; Active Subtitles</h3>
          {#if tracks?.relative_path}
            <span class="file-path" title={tracks.relative_path}>
              {tracks.relative_path}
            </span>
          {/if}
        </div>

        {#if tracksLoading && !tracks}
          <div class="loading-bar">Probing container headers (MKV/MP4)...</div>
        {:else if tracks}
          <div class="probe-summary-grid">
            <div class="probe-group">
              <span class="group-label">VIDEO / AUDIO</span>
              <div class="chip-row">
                {#if summary.containerLabel}
                  <span class="tech-tag">{summary.containerLabel}</span>
                {/if}
                {#if summary.resolution}
                  <span class="tech-tag tag-cyan">{summary.resolution}</span>
                {/if}
                {#if summary.videoCodec}
                  <span class="tech-tag">{summary.videoCodec}</span>
                {/if}
                {#if summary.hdrBadge}
                  <span class="tech-tag tag-gold">{summary.hdrBadge}</span>
                {/if}
                {#each summary.audioBadges as audio (audio.label)}
                  <span class="tech-tag tag-info">{audio.label}</span>
                {:else}
                  <span class="muted-note">No audio headers</span>
                {/each}
              </div>
            </div>

            <div class="probe-group">
              <span class="group-label">VI / EN INVENTORY</span>
              <div class="chip-row">
                {#each [summary.vi, summary.en] as sub (sub.language)}
                  <span
                    class="tech-tag"
                    class:tag-mint={sub.kind === 'sidecar' || sub.kind === 'both'}
                    class:tag-cyan={sub.kind === 'embedded'}
                    class:tag-missing={sub.kind === 'missing'}
                  >
                    {sub.badgeText}
                    {#if sub.sidecarProvider}
                      · {formatProviderName(sub.sidecarProvider)}
                    {/if}
                  </span>
                {/each}
              </div>
            </div>
          </div>
        {/if}
      </section>

      <!-- 1-Click Auto Fetch (VI + EN) -->
      <section class="autofetch-card">
        <div class="halftone-bleed" aria-hidden="true"></div>
        <div class="autofetch-header">
          <div class="autofetch-copy">
            <h3 class="panel-heading">1-Click Auto Fetch (VI + EN)</h3>
            <p class="panel-subcopy">
              Inspects embedded MKV/MP4 subtitle streams and existing disk sidecars first, then
              fetches and UTF-8 normalizes missing Vietnamese &amp; English subtitles.
            </p>
          </div>
          <div class="autofetch-controls">
            <label class="cyber-toggle">
              <input type="checkbox" bind:checked={forceAuto} disabled={autoFetching} />
              <span class="toggle-box"></span>
              <span class="toggle-label">Force sidecar</span>
            </label>
            <Button variant="primary" size="sm" loading={autoFetching} onclick={handleAutoFetch}>
              <Sparkles size={16} aria-hidden="true" /> 1-Click Auto Fetch (VI + EN)
            </Button>
          </div>
        </div>

        {#if autoFetchError}
          <div class="error-callout" role="alert">
            <CircleAlert size={17} aria-hidden="true" />
            <span>Auto-fetch failed: {autoFetchError}. Try Interactive Search below.</span>
          </div>
        {/if}

        {#if autoOutcomes.length > 0}
          <div class="outcomes-list" data-testid="subtitle-auto-outcomes">
            {#each autoOutcomes as outcome, idx (`${outcome.language}-${outcome.status}-${idx}`)}
              <div class="outcome-item outcome-{outcome.status}">
                <div class="outcome-badges">
                  <span class="lang-pill">{outcome.language.toUpperCase()}</span>
                  <span class="status-pill status-{outcome.status}">
                    {outcomeLabel(outcome)}
                  </span>
                </div>
                <span class="outcome-detail">{outcomeDescription(outcome)}</span>
              </div>
            {/each}
          </div>
        {/if}
      </section>
    {:else if canSearch}
      <section class="notice-banner">
        <Info class="notice-icon" size={20} aria-hidden="true" />
        <div class="notice-copy">
          <strong>Catalog Search Mode</strong>
          <span>
            {#if hasFile}
              Search ranked VI/EN subtitle candidates across OpenSubtitles, Subdl, and Podnapisi
              using this title's catalog metadata. Open from an episode file row or attach a probed
              file ID to write sidecars directly.
            {:else}
              No media file is imported on disk yet. You can preview VI/EN subtitle availability
              now; once the video file finishes importing, 1-Click Auto Fetch and sidecar writes
              activate automatically.
            {/if}
          </span>
        </div>
      </section>
    {:else}
      <section class="notice-banner">
        <ListPlus class="notice-icon" size={20} aria-hidden="true" />
        <div class="notice-copy">
          <strong>Add Title to Embedded Library First</strong>
          <span>
            Add this title to your Embedded Library and import or scan a media file so Bazarr-lite
            can resolve release metadata and save UTF-8 <code>.vi.srt</code> / <code>.en.srt</code>
            sidecars next to the video.
          </span>
        </div>
      </section>
    {/if}

    <!-- Interactive Candidate Search -->
    <section class="search-section">
      <div class="search-toolbar">
        <div class="toolbar-left">
          <h3 class="panel-heading">Interactive Candidate Search</h3>
          <div class="lang-segmented" role="group" aria-label="Target subtitle languages">
            <button
              type="button"
              class="seg-btn"
              class:active={langFilter === 'both'}
              onclick={() => (langFilter = 'both')}
            >
              VI + EN
            </button>
            <button
              type="button"
              class="seg-btn"
              class:active={langFilter === 'vi'}
              onclick={() => (langFilter = 'vi')}
            >
              VI
            </button>
            <button
              type="button"
              class="seg-btn"
              class:active={langFilter === 'en'}
              onclick={() => (langFilter = 'en')}
            >
              EN
            </button>
          </div>

          <label class="cyber-toggle">
            <input type="checkbox" bind:checked={includeHi} />
            <span class="toggle-box"></span>
            <span class="toggle-label">HI / SDH</span>
          </label>
        </div>

        <Button
          variant="primary"
          size="sm"
          disabled={!canSearch}
          loading={subtitlesStore.searching}
          onclick={handleSearch}
        >
          <TextSearch size={16} aria-hidden="true" /> Search Subtitles
        </Button>
      </div>

      {#if providerCounts.length > 1}
        <div class="provider-filters" role="group" aria-label="Filter by subtitle provider">
          <button
            type="button"
            class="provider-chip"
            class:active={activeProvider === 'all'}
            onclick={() => (activeProvider = 'all')}
          >
            ALL ({subtitlesStore.candidates.length})
          </button>
          {#each providerCounts as [provKey, count] (provKey)}
            <button
              type="button"
              class="provider-chip"
              class:active={activeProvider === provKey}
              onclick={() => (activeProvider = provKey)}
            >
              {formatProviderName(provKey)} ({count})
            </button>
          {/each}
        </div>
      {/if}

      {#if subtitlesStore.searchError}
        <div class="error-callout" role="alert">
          <TriangleAlert size={17} aria-hidden="true" />
          <span>
            Search failed: {subtitlesStore.searchError}. Verify provider API keys in Settings →
            Integrations or retry.
          </span>
        </div>
      {/if}

      {#if subtitlesStore.downloadError}
        <div class="error-callout" role="alert">
          <FileX size={17} aria-hidden="true" />
          <span>Download failed: {subtitlesStore.downloadError}</span>
        </div>
      {/if}

      <!-- Candidate List -->
      {#if subtitlesStore.searching}
        <div class="candidate-skeleton-list" aria-label="Searching subtitle providers">
          {#each [1, 2, 3] as row (row)}
            <div class="candidate-skeleton-row"></div>
          {/each}
        </div>
      {:else if filteredCandidates.length > 0}
        <div class="candidate-list" data-testid="subtitle-candidates">
          {#each filteredCandidates as candidate (subtitleCandidateKey(candidate))}
            {@const rowKey = subtitleCandidateKey(candidate)}
            {@const isDownloading = subtitlesStore.downloadingKey === rowKey}
            {@const isDownloaded = subtitlesStore.isCandidateDownloaded(validFileId, candidate)}
            {@const normLang = (
              normalizeSubtitleLang(candidate.language) ?? candidate.language
            ).toUpperCase()}
            <div class="candidate-row" class:downloaded={isDownloaded}>
              <div class="candidate-meta">
                <div class="candidate-tags">
                  <span class="lang-pill" class:is-vi={normLang === 'VI'}>
                    {normLang}
                  </span>
                  <span class="format-pill">{candidate.format.toUpperCase()}</span>
                  <span class="provider-pill">{formatProviderName(candidate.provider)}</span>
                  {#if candidate.hash_matched}
                    <span class="flag-pill flag-hash" title="Exact video hash match">
                      HASH MATCH
                    </span>
                  {/if}
                  {#if candidate.hearing_impaired}
                    <span class="flag-pill" title="Hearing Impaired / SDH">HI</span>
                  {/if}
                  {#if candidate.forced}
                    <span class="flag-pill flag-warn" title="Forced foreign-parts track">
                      FORCED
                    </span>
                  {/if}
                </div>
                <div class="release-line" title={candidate.release_name}>
                  {candidate.release_name || 'Untitled release'}
                </div>
                {#if candidate.download_count > 0}
                  <div class="candidate-stats">
                    {candidate.download_count.toLocaleString()} downloads
                  </div>
                {/if}
              </div>

              <div class="candidate-actions">
                <span
                  class="score-badge {scoreTierClass(candidate.score)}"
                  title={scoreBreakdownTooltip(candidate)}
                >
                  SCORE {candidate.score}
                </span>

                {#if validFileId !== null}
                  <Button
                    variant={isDownloaded ? 'primary' : 'ghost'}
                    accent={isDownloaded ? 'var(--cui-success)' : undefined}
                    size="sm"
                    loading={isDownloading}
                    disabled={subtitlesStore.downloadingKey !== null && !isDownloading}
                    onclick={() => handleDownload(candidate)}
                  >
                    {#if isDownloaded}<CircleCheck size={16} aria-hidden="true" />{:else}<Download
                        size={16}
                        aria-hidden="true"
                      />{/if}
                    {isDownloaded ? 'Downloaded' : 'Download Sidecar'}
                  </Button>
                {:else}
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled
                    title="Import or scan a media file on disk to write sidecar subtitles"
                  >
                    <Lock size={16} aria-hidden="true" /> Needs Disk File
                  </Button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {:else if subtitlesStore.hasSearched}
        <div class="empty-candidates">
          <CaptionsOff class="empty-icon" size={28} aria-hidden="true" />
          <p class="empty-title">No matching subtitle candidates found</p>
          <p class="empty-hint">
            Toggle <strong>HI / SDH</strong> or switch language filter between <strong>VI</strong>
            and <strong>EN</strong>, or add OpenSubtitles / Subdl credentials in Settings →
            Integrations.
          </p>
        </div>
      {:else}
        <div class="empty-candidates">
          <Search class="empty-icon" size={28} aria-hidden="true" />
          <p class="empty-title">Ready to query active subtitle providers</p>
          <p class="empty-hint">
            Select <strong>VI + EN</strong>, <strong>VI</strong>, or <strong>EN</strong> above and
            click <strong>Search Subtitles</strong> to rank releases from OpenSubtitles, Subdl, and Podnapisi.
          </p>
        </div>
      {/if}
    </section>
  </div>
</Modal>

<style>
  .header-main {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .header-title-row {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .header-title-row :global(.header-icon) {
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .modal-title {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 800;
    color: var(--cui-text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .header-telemetry {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .subtitle-modal-content {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }

  .inventory-panel,
  .autofetch-card,
  .search-section,
  .notice-banner {
    position: relative;
    padding: var(--cui-space-md);
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    overflow: hidden;
  }

  .autofetch-card {
    border-color: color-mix(in srgb, var(--cui-primary) 28%, var(--cui-glass-border));
    background: linear-gradient(
      145deg,
      color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-2)) 0%,
      var(--cui-surface-2) 70%
    );
  }

  .halftone-bleed {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .panel-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    margin-bottom: var(--cui-space-sm);
  }

  .panel-heading {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-primary);
    letter-spacing: -0.01em;
  }

  .panel-subcopy {
    margin-top: 4px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.5;
    max-width: 60ch;
  }

  .file-path {
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    color: var(--cui-text-tertiary);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .loading-bar {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    padding: var(--cui-space-xs) 0;
  }

  .probe-summary-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: var(--cui-space-sm);
  }

  .probe-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .group-label {
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.12em;
    color: var(--cui-text-tertiary);
  }

  .chip-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .tech-tag {
    padding: 3px 8px;
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-weight: 800;
    letter-spacing: 0.05em;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    color: var(--cui-text-secondary);
  }

  .tech-tag.tag-cyan {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }

  .tech-tag.tag-mint {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
  }

  .tech-tag.tag-gold {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 12%, transparent);
  }

  .tech-tag.tag-info {
    color: var(--cui-text-primary);
    border-color: color-mix(in srgb, var(--cui-info) 30%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-info) 10%, transparent);
  }

  .tech-tag.tag-missing {
    color: var(--cui-text-tertiary);
    border-style: dashed;
    background: transparent;
  }

  .muted-note {
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    color: var(--cui-text-tertiary);
  }

  .autofetch-header {
    position: relative;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
  }

  .autofetch-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .outcomes-list {
    position: relative;
    z-index: 1;
    margin-top: var(--cui-space-sm);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .outcome-item {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    padding: 8px 10px;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }

  .outcome-item.outcome-downloaded,
  .outcome-item.outcome-already_sidecar {
    border-color: color-mix(in srgb, var(--cui-secondary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 7%, var(--cui-surface-1));
  }

  .outcome-item.outcome-already_embedded {
    border-color: color-mix(in srgb, var(--cui-primary) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-1));
  }

  .outcome-item.outcome-missing {
    border-color: color-mix(in srgb, var(--cui-gold) 35%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 7%, var(--cui-surface-1));
  }

  .outcome-badges {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .status-pill {
    padding: 2px 7px;
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.06em;
    border: 1px solid var(--cui-glass-border);
  }

  .status-pill.status-downloaded,
  .status-pill.status-already_sidecar {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 14%, transparent);
  }

  .status-pill.status-already_embedded {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
  }

  .status-pill.status-missing {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 14%, transparent);
  }

  .outcome-detail {
    font-family: var(--cui-font-mono);
    font-size: 11px;
    color: var(--cui-text-secondary);
  }

  .notice-banner {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    border-color: color-mix(in srgb, var(--cui-primary) 26%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 6%, var(--cui-surface-2));
  }

  .notice-banner :global(.notice-icon) {
    color: var(--cui-primary);
    flex-shrink: 0;
    margin-top: 1px;
  }

  .notice-copy {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.5;
  }

  .notice-copy strong {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
  }

  .notice-copy code {
    font-family: var(--cui-font-mono);
    color: var(--cui-primary);
  }

  .search-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    margin-bottom: var(--cui-space-sm);
  }

  .toolbar-left {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-sm);
  }

  .lang-segmented {
    display: inline-flex;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
  }

  .seg-btn {
    min-height: 32px;
    padding: 4px 11px;
    border: none;
    border-right: 1px solid var(--cui-glass-border);
    background: transparent;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-weight: 800;
    letter-spacing: 0.08em;
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .seg-btn:last-child {
    border-right: none;
  }

  .seg-btn:hover:not(.active) {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }

  .seg-btn.active {
    background: color-mix(in srgb, var(--cui-primary) 16%, transparent);
    color: var(--cui-primary);
  }

  .cyber-toggle {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    user-select: none;
    min-height: 32px;
  }

  .cyber-toggle input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }

  .toggle-box {
    width: 15px;
    height: 15px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-input-bg);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .cyber-toggle input:checked + .toggle-box {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 26%, transparent);
    box-shadow: inset 0 0 0 3px var(--cui-primary);
  }

  .cyber-toggle input:focus-visible + .toggle-box {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  .toggle-label {
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
  }

  .provider-filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: var(--cui-space-sm);
  }

  .provider-chip {
    min-height: 28px;
    padding: 3px 10px;
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    cursor: pointer;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .provider-chip.active,
  .provider-chip:hover {
    border-color: var(--cui-primary);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }

  .error-callout {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    padding: 9px 12px;
    margin-top: var(--cui-space-xs);
    margin-bottom: var(--cui-space-xs);
    border: 1px solid color-mix(in srgb, var(--cui-danger) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .error-callout :global(svg) {
    flex-shrink: 0;
  }

  .candidate-list,
  .candidate-skeleton-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .candidate-skeleton-row {
    height: 68px;
    border: 1px solid var(--cui-glass-border);
    background: linear-gradient(
      90deg,
      var(--cui-surface-1) 0%,
      var(--cui-surface-hover) 50%,
      var(--cui-surface-1) 100%
    );
    background-size: 200% 100%;
    animation: modal-row-shimmer 1.4s var(--cui-ease-standard) infinite;
  }

  @keyframes modal-row-shimmer {
    0% {
      background-position: 100% 0;
    }
    100% {
      background-position: -100% 0;
    }
  }

  .candidate-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding: 10px 12px;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      background var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .candidate-row:hover {
    border-color: var(--cui-glass-border-active);
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-2));
  }

  .candidate-row.downloaded {
    border-color: color-mix(in srgb, var(--cui-secondary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 6%, var(--cui-surface-1));
  }

  .candidate-meta {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    flex: 1 1 320px;
  }

  .candidate-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .lang-pill,
  .format-pill,
  .provider-pill,
  .flag-pill {
    padding: 2px 7px;
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    border: 1px solid var(--cui-glass-border);
  }

  .lang-pill {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-primary) 13%, transparent);
  }

  .lang-pill.is-vi {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 13%, transparent);
  }

  .format-pill {
    color: var(--cui-text-primary);
    background: var(--cui-surface-3);
  }

  .provider-pill {
    color: var(--cui-score-elite);
    border-color: color-mix(in srgb, var(--cui-score-elite) 38%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-score-elite) 12%, transparent);
  }

  .flag-pill {
    color: var(--cui-text-secondary);
    background: var(--cui-surface-hover);
  }

  .flag-pill.flag-hash {
    color: var(--cui-secondary);
    border-color: color-mix(in srgb, var(--cui-secondary) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-secondary) 10%, transparent);
  }

  .flag-pill.flag-warn {
    color: var(--cui-gold);
    border-color: color-mix(in srgb, var(--cui-gold) 40%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-gold) 10%, transparent);
  }

  .release-line {
    font-family: var(--cui-font-mono);
    font-size: 11.5px;
    color: var(--cui-text-primary);
    word-break: break-all;
    line-height: 1.35;
  }

  .candidate-stats {
    font-family: var(--cui-font-mono);
    font-size: 10px;
    color: var(--cui-text-tertiary);
    font-variant-numeric: tabular-nums;
  }

  .candidate-actions {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    flex-shrink: 0;
  }

  .score-badge {
    padding: 4px 8px;
    font-family: var(--cui-font-mono);
    font-size: 10.5px;
    font-weight: 800;
    letter-spacing: 0.06em;
    font-variant-numeric: tabular-nums;
    border: 1px solid var(--cui-glass-border);
  }

  .score-badge.score-elite {
    color: var(--cui-score-elite);
    border-color: color-mix(in srgb, var(--cui-score-elite) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-score-elite) 14%, transparent);
  }

  .score-badge.score-optimal {
    color: var(--cui-score-optimal);
    border-color: color-mix(in srgb, var(--cui-score-optimal) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-score-optimal) 14%, transparent);
  }

  .score-badge.score-suboptimal {
    color: var(--cui-score-suboptimal);
    border-color: color-mix(in srgb, var(--cui-score-suboptimal) 45%, var(--cui-glass-border));
    background: color-mix(in srgb, var(--cui-score-suboptimal) 14%, transparent);
  }

  .empty-candidates {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 6px;
    padding: var(--cui-space-lg) var(--cui-space-md);
    border: 1px dashed var(--cui-glass-border);
    background: color-mix(in srgb, var(--cui-surface-1) 70%, transparent);
    overflow: hidden;
  }

  .empty-candidates::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .empty-candidates :global(.empty-icon) {
    color: var(--cui-primary);
    opacity: 0.55;
  }

  .empty-title {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .empty-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    max-width: 54ch;
    line-height: 1.5;
  }

  .empty-hint strong {
    color: var(--cui-text-primary);
  }

  @media (max-width: 640px) {
    .candidate-actions {
      width: 100%;
      justify-content: space-between;
    }
  }
</style>
