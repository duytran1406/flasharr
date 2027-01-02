<script lang="ts">
  import {
    Archive,
    ArrowLeft,
    BookOpen,
    Loader2,
    Lock,
    Pause,
    Play,
    Plus,
    RefreshCw,
    Save,
    Search,
    SlidersHorizontal,
    Sparkles,
    Trash2,
    Unlock,
    Users,
    X,
  } from 'lucide-svelte';
  import { onDestroy } from 'svelte';
  import { Badge, Button } from '@media-set/core-ui';
  import LucianSelect from '$lib/components/ui/LucianSelect.svelte';
  import TitleBibleStatusPill from '$lib/components/dubbing/TitleBibleStatusPill.svelte';
  import TitleSubtitleArchivePanel from '$lib/components/subtitles/TitleSubtitleArchivePanel.svelte';
  import { ApiError } from '$lib/api/errors';
  import {
    evolveDubbingTitle,
    fetchDubbingTitle,
    fetchDubbingTitles,
    fetchDubbingTitleSubtitles,
    fetchDubbingVoices,
    fetchDubbingVoiceSample,
    formatDubbingApiError,
    initializeDubbingTitle,
    parseCanonicalScopeKey,
    saveDubbingTitle,
    voiceSampleUrl,
    type DubbingTitleRosterEntry,
    type DubbingTitleSummary,
    type DubbingTitleVoiceMapping,
    type DubbingUnifiedTitle,
    type DubbingVoice,
    type DubbingVoicesFacets,
    type TitleSubtitleArchiveItem,
  } from '$lib/api/dubbing';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    scopeKey?: string | null;
    initialTitle?: string | null;
    backHref?: string | null;
    readOnly?: boolean;
    onSelectScope?: (scopeKey: string, title?: string) => void;
    onOpenSettings?: () => void;
  }

  let {
    scopeKey = null,
    initialTitle = null,
    backHref = null,
    readOnly = false,
    onSelectScope,
    onOpenSettings,
  }: Props = $props();

  const GENRE_PRESETS = [
    { value: '', label: 'Auto / Default' },
    { value: 'family_all_ages', label: 'Family / All Ages' },
    { value: 'action_thriller', label: 'Action / Thriller' },
    { value: 'drama_romance', label: 'Drama / Romance' },
    { value: 'historical_period', label: 'Historical / Period (Cổ trang)' },
    { value: 'comedy_slice', label: 'Comedy / Slice of Life' },
    { value: 'scifi_fantasy', label: 'Sci-Fi / Fantasy' },
    { value: 'documentary', label: 'Documentary' },
  ];

  // Titles list (browser)
  let titles = $state<DubbingTitleSummary[]>([]);
  let titlesLoading = $state(false);
  let titleSearch = $state('');
  let titleMediaFilter = $state<'all' | 'tv' | 'movie'>('all');

  // Active unified title state (SSOT = Dubarr DB)
  let activeScope = $state<string | null>(null);
  let activeTitle = $state<DubbingUnifiedTitle | null>(null);
  let titleLoading = $state(false);
  let titleNotFound = $state(false);
  let titleError = $state<string | null>(null);
  let initializing = $state(false);
  let saving = $state(false);
  let evolving = $state(false);
  let titleSubtitles = $state<TitleSubtitleArchiveItem[]>([]);
  let editorTab = $state<'casting' | 'bible' | 'archive'>('casting');

  // Editable drafts mirrored directly from Dubarr response
  let draftTitle = $state('');
  let draftGenrePreset = $state('');
  let draftToneNotes = $state('');
  let draftGlossary = $state<Array<{ key: string; value: string }>>([]);
  let draftHonorifics = $state<Array<{ key: string; value: string }>>([]);
  let draftForbidden = $state<string[]>([]);
  let draftRoster = $state<DubbingTitleRosterEntry[]>([]);
  let draftMappings = $state<Record<string, DubbingTitleVoiceMapping>>({});

  let newGlossaryKey = $state('');
  let newGlossaryVal = $state('');
  let newHonorificKey = $state('');
  let newHonorificVal = $state('');
  let newForbiddenTerm = $state('');

  // Multi-tag voices catalog & facets
  let voices = $state<DubbingVoice[]>([]);
  let facets = $state<DubbingVoicesFacets>({ genders: [], ages: [], accents: [], styles: [] });
  let voicesLoading = $state(false);
  let voiceQ = $state('');
  let filterGender = $state('');
  let filterAge = $state('');
  let filterAccent = $state('');
  let filterStyle = $state('');
  let pickingForCharId = $state<string | null>(null);

  // Sample audio preview
  let playingVoiceId = $state<string | null>(null);
  let previewAudio: HTMLAudioElement | null = null;
  let previewObjectUrl: string | null = null;

  const safeBackHref = $derived(
    backHref && backHref.startsWith('/') && !backHref.startsWith('//') ? backHref : null,
  );
  const parsedScope = $derived(parseCanonicalScopeKey(activeScope));
  const filteredTitles = $derived.by(() => {
    const q = titleSearch.trim().toLowerCase();
    return titles.filter((item) => {
      if (titleMediaFilter !== 'all' && (item.media_type ?? '').toLowerCase() !== titleMediaFilter) {
        return false;
      }
      if (!q) return true;
      return (
        String(item.title ?? '').toLowerCase().includes(q) ||
        String(item.scope_key ?? '').toLowerCase().includes(q)
      );
    });
  });

  function stopPreview() {
    if (previewAudio) {
      previewAudio.pause();
      previewAudio = null;
    }
    if (previewObjectUrl) {
      URL.revokeObjectURL(previewObjectUrl);
      previewObjectUrl = null;
    }
    playingVoiceId = null;
  }

  onDestroy(stopPreview);

  async function togglePreview(voice: DubbingVoice) {
    if (playingVoiceId === voice.voice_id) {
      stopPreview();
      return;
    }
    stopPreview();
    playingVoiceId = voice.voice_id;
    try {
      const urlStr = voiceSampleUrl(voice.voice_id, voice.provider);
      const res = await fetchDubbingVoiceSample(urlStr);
      if (!res.ok || !res.blob) {
        toasts.error('Could not play voice sample.');
        stopPreview();
        return;
      }
      const url = URL.createObjectURL(res.blob);
      previewObjectUrl = url;
      const audio = new Audio(url);
      previewAudio = audio;
      audio.onended = stopPreview;
      audio.onerror = stopPreview;
      await audio.play();
    } catch {
      toasts.error('Could not play voice sample.');
      stopPreview();
    }
  }

  function hydrateDrafts(data: DubbingUnifiedTitle) {
    activeTitle = data;
    draftTitle = String(data.title ?? initialTitle ?? '');
    const bible = data.bible ?? {};
    draftGenrePreset = String(bible.genre_preset ?? '');
    draftToneNotes = String(bible.tone_notes ?? '');
    draftGlossary = Object.entries(bible.glossary ?? {}).map(([key, value]) => ({
      key,
      value: String(value ?? ''),
    }));

    const honorificRows: Array<{ key: string; value: string }> = [];
    for (const [k, v] of Object.entries(bible.honorific_pairs ?? {})) {
      if (typeof v === 'string') {
        honorificRows.push({ key: k, value: v });
      } else if (v && typeof v === 'object') {
        for (const [to, pair] of Object.entries(v)) {
          honorificRows.push({ key: `${k}->${to}`, value: String(pair ?? '') });
        }
      }
    }
    draftHonorifics = honorificRows;
    draftForbidden = Array.isArray(bible.forbidden_terms)
      ? bible.forbidden_terms.map((t) => String(t)).filter(Boolean)
      : [];

    const mappings: Record<string, DubbingTitleVoiceMapping> = {};
    for (const [charId, entry] of Object.entries(data.voice_mappings ?? {})) {
      mappings[charId] = { ...entry };
    }
    const roster = Array.isArray(data.roster) ? data.roster.map((r) => ({ ...r })) : [];
    for (const r of roster) {
      const cid = r.character_id;
      if (cid && !mappings[cid] && r.voice_id) {
        mappings[cid] = {
          voice_id: r.voice_id,
          voice_name: r.voice_name ?? '',
          pitch_shift: typeof r.pitch_shift === 'number' ? r.pitch_shift : 1.0,
          provider: r.provider ?? undefined,
          locked: Boolean(r.locked),
        };
      }
    }
    draftRoster = roster;
    draftMappings = mappings;
  }

  async function loadTitlesList() {
    titlesLoading = true;
    try {
      const res = await fetchDubbingTitles();
      titles = Array.isArray(res.titles) ? res.titles : [];
    } catch {
      titles = [];
    } finally {
      titlesLoading = false;
    }
  }

  async function loadVoices() {
    voicesLoading = true;
    try {
      const res = await fetchDubbingVoices({
        q: voiceQ.trim() || undefined,
        gender: filterGender || undefined,
        age: filterAge || undefined,
        accent: filterAccent || undefined,
        style: filterStyle || undefined,
        language: 'vi',
        page: 1,
        page_size: 80,
      });
      voices = Array.isArray(res.voices) ? res.voices : [];
      if (res.facets) {
        facets = {
          genders: Array.isArray(res.facets.genders) ? res.facets.genders : [],
          ages: Array.isArray(res.facets.ages) ? res.facets.ages : [],
          accents: Array.isArray(res.facets.accents) ? res.facets.accents : [],
          styles: Array.isArray(res.facets.styles) ? res.facets.styles : [],
        };
      }
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Unable to load voice catalog.'));
    } finally {
      voicesLoading = false;
    }
  }

  async function loadTitleSubtitles(target: string) {
    try {
      const res = await fetchDubbingTitleSubtitles(target);
      titleSubtitles = Array.isArray(res.subtitles) ? res.subtitles : [];
    } catch {
      titleSubtitles = [];
    }
  }

  async function loadTitle(target: string) {
    titleLoading = true;
    titleNotFound = false;
    titleError = null;
    activeTitle = null;
    try {
      const [data] = await Promise.all([
        fetchDubbingTitle(target),
        loadTitleSubtitles(target),
      ]);
      hydrateDrafts(data);
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) {
        titleNotFound = true;
      } else {
        titleError = formatDubbingApiError(err, 'Unable to load title from Dubarr.');
      }
    } finally {
      titleLoading = false;
    }
  }

  async function handleEvolveTitle() {
    if (!activeScope || evolving || readOnly) return;
    evolving = true;
    try {
      const res = await evolveDubbingTitle(activeScope, {
        use_flasharr: true,
        include_approved_generated: true,
      });
      if (res.cooldown_active) {
        toasts.info('Series Bible cooldown is active.');
      } else {
        toasts.success(`Evolved Series Bible (${res.mined_count ?? 0} VI episodes).`);
      }
      await loadTitle(activeScope);
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Failed to evolve Series Bible.'));
    } finally {
      evolving = false;
    }
  }

  $effect(() => {
    void loadTitlesList();
    void loadVoices();
  });

  $effect(() => {
    const incoming = scopeKey?.trim() || null;
    if (incoming && incoming !== activeScope) {
      activeScope = incoming;
      void loadTitle(incoming);
    }
  });

  function selectScope(key: string | undefined, title?: string) {
    if (!key) return;
    activeScope = key;
    pickingForCharId = null;
    onSelectScope?.(key, title);
    void loadTitle(key);
  }

  async function handleInitialize() {
    if (!activeScope || !parsedScope || initializing) return;
    initializing = true;
    titleError = null;
    try {
      const res = await initializeDubbingTitle({
        scope_key: activeScope,
        tmdb_id: parsedScope.tmdbId,
        media_type: parsedScope.mediaType,
        title: initialTitle?.trim() || activeScope,
      });
      hydrateDrafts(res);
      titleNotFound = false;
      toasts.success('Initialized Bible & TMDB cast in Dubarr.');
      void loadTitlesList();
    } catch (err) {
      titleError = formatDubbingApiError(err, 'Failed to initialize title from TMDB.');
    } finally {
      initializing = false;
    }
  }

  function updateMapping(charId: string, patch: Partial<DubbingTitleVoiceMapping>) {
    const prev = draftMappings[charId] ?? { pitch_shift: 1.0, locked: false };
    draftMappings = {
      ...draftMappings,
      [charId]: { ...prev, ...patch },
    };
  }

  function assignVoice(charId: string, voice: DubbingVoice) {
    updateMapping(charId, {
      voice_id: voice.voice_id,
      voice_name: voice.name,
      provider: voice.provider ?? undefined,
      locked: true,
    });
    pickingForCharId = null;
  }

  function toggleVoiceFacet(kind: 'gender' | 'age' | 'accent' | 'style', value: string) {
    if (kind === 'gender') filterGender = filterGender === value ? '' : value;
    if (kind === 'age') filterAge = filterAge === value ? '' : value;
    if (kind === 'accent') filterAccent = filterAccent === value ? '' : value;
    if (kind === 'style') filterStyle = filterStyle === value ? '' : value;
    void loadVoices();
  }

  function clearVoiceFilters() {
    voiceQ = '';
    filterGender = '';
    filterAge = '';
    filterAccent = '';
    filterStyle = '';
    void loadVoices();
  }

  function addGlossary() {
    const k = newGlossaryKey.trim();
    const v = newGlossaryVal.trim();
    if (!k || !v) return;
    draftGlossary = [...draftGlossary.filter((r) => r.key !== k), { key: k, value: v }];
    newGlossaryKey = '';
    newGlossaryVal = '';
  }

  function addHonorific() {
    const k = newHonorificKey.trim();
    const v = newHonorificVal.trim();
    if (!k || !v) return;
    draftHonorifics = [...draftHonorifics.filter((r) => r.key !== k), { key: k, value: v }];
    newHonorificKey = '';
    newHonorificVal = '';
  }

  function addForbidden() {
    const t = newForbiddenTerm.trim();
    if (!t || draftForbidden.includes(t)) return;
    draftForbidden = [...draftForbidden, t];
    newForbiddenTerm = '';
  }

  async function handleSave() {
    if (!activeScope || !activeTitle || saving || readOnly) return;
    saving = true;
    try {
      const glossary: Record<string, string> = {};
      for (const row of draftGlossary) {
        if (row.key.trim()) glossary[row.key.trim()] = row.value.trim();
      }
      const honorific_pairs: Record<string, string> = {};
      for (const row of draftHonorifics) {
        if (row.key.trim()) honorific_pairs[row.key.trim()] = row.value.trim();
      }
      const mergedRoster = draftRoster.map((r) => {
        const m = draftMappings[r.character_id];
        return {
          ...r,
          voice_id: m?.voice_id ?? r.voice_id,
          voice_name: m?.voice_name ?? r.voice_name,
          pitch_shift: m?.pitch_shift ?? r.pitch_shift ?? 1.0,
          provider: m?.provider ?? r.provider,
          locked: m?.locked ?? r.locked ?? false,
        };
      });
      const updated = await saveDubbingTitle(activeScope, {
        title: draftTitle.trim() || activeTitle.title,
        bible: {
          genre_preset: draftGenrePreset || undefined,
          tone_notes: draftToneNotes,
          glossary,
          honorific_pairs,
          forbidden_terms: draftForbidden,
        },
        roster: mergedRoster,
        voice_mappings: draftMappings,
      });
      hydrateDrafts(updated);
      toasts.success('Saved Voices & Series Bible to Dubarr.');
      void loadTitlesList();
    } catch (err) {
      toasts.error(formatDubbingApiError(err, 'Failed to save title to Dubarr.'));
    } finally {
      saving = false;
    }
  }
</script>

<section class="bento-card dvb-root" aria-label="Voices and Series Bible">
  <header class="dvb-header">
    <div class="dvb-title-group">
      {#if safeBackHref}
        <a class="cui-button" data-variant="ghost" href={safeBackHref}>
          <ArrowLeft size={14} aria-hidden="true" />
          <span>Back to Library</span>
        </a>
      {/if}
      <BookOpen size={17} aria-hidden="true" />
      <div>
        <h2>Voices &amp; Series Bible</h2>
        <p class="dvb-sub">Assign cast voices, edit translation guides, and review archived subtitles synced with Dubarr.</p>
      </div>
    </div>
    <div class="dvb-header-actions">
      <Button variant="ghost" size="sm" onclick={() => void loadTitlesList()} disabled={titlesLoading}>
        <RefreshCw size={14} aria-hidden="true" /> Refresh
      </Button>
      {#if !readOnly && onOpenSettings}
        <Button variant="secondary" size="sm" onclick={onOpenSettings}>
          <SlidersHorizontal size={14} aria-hidden="true" /> Providers
        </Button>
      {/if}
    </div>
  </header>

  <div class="dvb-layout">
    <aside class="dvb-sidebar" aria-label="Managed titles">
      <div class="dvb-search-row">
        <Search size={14} aria-hidden="true" />
        <input type="search" placeholder="Search title or TMDB ID…" bind:value={titleSearch} />
      </div>
      <div class="dvb-chip-row" role="group" aria-label="Filter media type">
        {#each ['all', 'tv', 'movie'] as mt (mt)}
          <button
            type="button"
            class="dvb-chip"
            class:active={titleMediaFilter === mt}
            onclick={() => (titleMediaFilter = mt as 'all' | 'tv' | 'movie')}
          >
            {mt === 'all' ? 'All' : mt === 'tv' ? 'TV' : 'Movies'}
          </button>
        {/each}
      </div>

      <div class="dvb-title-list">
        {#if titlesLoading && titles.length === 0}
          <p class="dvb-muted"><Loader2 size={14} class="spin" aria-hidden="true" /> Loading titles…</p>
        {:else if filteredTitles.length === 0}
          <p class="dvb-muted">No managed titles found in Dubarr yet.</p>
        {:else}
          {#each filteredTitles as item (item.scope_key)}
            <button
              type="button"
              class="dvb-title-card"
              class:active={activeScope === item.scope_key}
              onclick={() => selectScope(item.scope_key, item.title)}
            >
              <strong>{item.title || item.scope_key}</strong>
              <span class="mono dvb-card-meta">
                {#if item.scope_key}{item.scope_key} · {/if}{item.mapped_count ?? 0}/{item.character_count ?? 0} cast assigned
              </span>
            </button>
          {/each}
        {/if}
      </div>
    </aside>

    <div class="dvb-main">
      {#if !activeScope}
        <div class="dvb-empty">
          <span class="dvb-empty-icon" aria-hidden="true"><Users size={22} /></span>
          <strong>Select a title to get started</strong>
          <p>Choose a movie or series on the left to manage character voice assignments, translation glossary, and archived subtitles.</p>
        </div>
      {:else if titleLoading}
        <div class="dvb-empty">
          <Loader2 size={24} class="spin" aria-hidden="true" />
          <p>Loading <span class="mono">{activeScope}</span>…</p>
        </div>
      {:else if titleNotFound}
        <div class="dvb-empty">
          <Sparkles size={28} aria-hidden="true" />
          <h3>{initialTitle || activeScope}</h3>
          <p class="mono dvb-muted">{activeScope}</p>
          <p>This title has not been initialized in Dubarr yet.</p>
          {#if titleError}
            <p class="dvb-error">{titleError}</p>
          {/if}
          {#if parsedScope && !readOnly}
            <Button variant="primary" size="sm" onclick={() => void handleInitialize()} disabled={initializing}>
              {#if initializing}
                <Loader2 size={14} class="spin" aria-hidden="true" /> Initializing…
              {:else}
                <Sparkles size={14} aria-hidden="true" /> Initialize Bible &amp; Cast from TMDB
              {/if}
            </Button>
          {/if}
        </div>
      {:else if titleError}
        <div class="dvb-empty">
          <p class="dvb-error">{titleError}</p>
          <Button variant="secondary" size="sm" onclick={() => activeScope && void loadTitle(activeScope)}>
            Retry
          </Button>
        </div>
      {:else if activeTitle}
        <div class="dvb-active-head">
          <div class="dvb-active-info">
            {#if activeTitle.poster_url}
              <img class="dvb-poster" src={activeTitle.poster_url} alt={draftTitle} />
            {/if}
            <div>
              <input
                class="dvb-title-input"
                type="text"
                aria-label="Localized title"
                bind:value={draftTitle}
                disabled={readOnly}
              />
              <div class="dvb-badges">
                <Badge tone="info" size="xs" mono>{activeScope}</Badge>
                <Badge tone="neutral" size="xs">
                  {draftRoster.filter((r) => Boolean(draftMappings[r.character_id]?.voice_id)).length}/{draftRoster.length} cast mapped
                </Badge>
                <TitleBibleStatusPill
                  scopeKey={activeScope}
                  bible={activeTitle.bible ?? null}
                  subtitles={titleSubtitles}
                  {evolving}
                  compact
                  onEvolve={!readOnly ? handleEvolveTitle : undefined}
                />
              </div>
            </div>
          </div>
          <div class="dvb-active-actions">
            <Button variant="ghost" size="sm" onclick={() => activeScope && void loadTitle(activeScope)}>
              <RefreshCw size={14} aria-hidden="true" /> Reload
            </Button>
            {#if !readOnly}
              <Button variant="primary" size="sm" onclick={() => void handleSave()} disabled={saving}>
                {#if saving}
                  <Loader2 size={14} class="spin" aria-hidden="true" /> Saving…
                {:else}
                  <Save size={14} aria-hidden="true" /> Save to Dubarr
                {/if}
              </Button>
            {/if}
          </div>
        </div>

        <div class="dvb-tabs" role="tablist">
          <button
            type="button"
            role="tab"
            class="dvb-tab"
            class:active={editorTab === 'casting'}
            aria-selected={editorTab === 'casting'}
            onclick={() => (editorTab = 'casting')}
          >
            <Users size={14} aria-hidden="true" /> Casting ({draftRoster.length})
          </button>
          <button
            type="button"
            role="tab"
            class="dvb-tab"
            class:active={editorTab === 'bible'}
            aria-selected={editorTab === 'bible'}
            onclick={() => (editorTab = 'bible')}
          >
            <BookOpen size={14} aria-hidden="true" /> Series Bible
          </button>
          <button
            type="button"
            role="tab"
            class="dvb-tab"
            class:active={editorTab === 'archive'}
            aria-selected={editorTab === 'archive'}
            onclick={() => (editorTab = 'archive')}
            data-testid="dvb-tab-archive"
          >
            <Archive size={14} aria-hidden="true" /> Subtitle Archive ({titleSubtitles.length})
          </button>
        </div>

        {#if editorTab === 'casting'}
          <div class="dvb-cast-list">
            {#if draftRoster.length === 0}
              <p class="dvb-muted">No cast members in this title yet.</p>
            {:else}
              {#each draftRoster as member (member.character_id)}
                {@const m = draftMappings[member.character_id] ?? {}}
                {@const isPicking = pickingForCharId === member.character_id}
                <article class="dvb-cast-card">
                  <div class="dvb-cast-row">
                    {#if member.actor_image_url}
                      <img class="dvb-avatar" src={member.actor_image_url} alt={member.actor_name ?? member.name} />
                    {:else}
                      <div class="dvb-avatar dvb-avatar-fallback">{(member.name || member.character_id).slice(0, 2).toUpperCase()}</div>
                    {/if}
                    <div class="dvb-cast-names">
                      <input
                        type="text"
                        class="dvb-inline-input"
                        placeholder={member.name || member.character_id}
                        aria-label="Localized character name"
                        value={member.localized_name ?? member.name ?? ''}
                        oninput={(e) => (member.localized_name = (e.currentTarget as HTMLInputElement).value)}
                        disabled={readOnly}
                      />
                      <span class="dvb-muted">
                        {member.actor_name ? `${member.actor_name} as ` : ''}{member.name || member.character_id}
                      </span>
                    </div>
                    <div class="dvb-cast-controls">
                      <button
                        type="button"
                        class="dvb-voice-btn"
                        onclick={() => (pickingForCharId = isPicking ? null : member.character_id)}
                        disabled={readOnly}
                      >
                        {m.voice_name || m.voice_id || 'Pick voice…'}
                      </button>
                      <label class="dvb-pitch" title="Pitch shift">
                        <span class="mono">{(m.pitch_shift ?? 1.0).toFixed(2)}×</span>
                        <input
                          type="range"
                          min="0.8"
                          max="1.2"
                          step="0.01"
                          value={m.pitch_shift ?? 1.0}
                          oninput={(e) => updateMapping(member.character_id, { pitch_shift: Number((e.currentTarget as HTMLInputElement).value) })}
                          disabled={readOnly}
                        />
                      </label>
                      <button
                        type="button"
                        class="cui-icon-button"
                        title={m.locked ? 'Locked' : 'Unlocked'}
                        onclick={() => updateMapping(member.character_id, { locked: !m.locked })}
                        disabled={readOnly}
                      >
                        {#if m.locked}<Lock size={14} />{:else}<Unlock size={14} />{/if}
                      </button>
                    </div>
                  </div>

                  {#if isPicking}
                    <div class="dvb-picker">
                      <div class="dvb-picker-head">
                        <div class="dvb-search-row">
                          <Search size={13} aria-hidden="true" />
                          <input
                            type="search"
                            placeholder="Search voice name or tag…"
                            bind:value={voiceQ}
                            onkeydown={(e) => e.key === 'Enter' && void loadVoices()}
                          />
                        </div>
                        <Button variant="ghost" size="sm" onclick={() => void loadVoices()}>Apply</Button>
                        <Button variant="ghost" size="sm" onclick={clearVoiceFilters}>Reset</Button>
                      </div>
                      {#if facets.genders.length || facets.ages.length || facets.accents.length || facets.styles.length}
                        <div class="dvb-facet-grid">
                          {#each facets.genders as g (g)}
                            <button type="button" class="dvb-chip" class:active={filterGender === g} onclick={() => toggleVoiceFacet('gender', g)}>{g}</button>
                          {/each}
                          {#each facets.ages as a (a)}
                            <button type="button" class="dvb-chip" class:active={filterAge === a} onclick={() => toggleVoiceFacet('age', a)}>{a}</button>
                          {/each}
                          {#each facets.accents as ac (ac)}
                            <button type="button" class="dvb-chip" class:active={filterAccent === ac} onclick={() => toggleVoiceFacet('accent', ac)}>{ac}</button>
                          {/each}
                          {#each facets.styles.slice(0, 8) as st (st)}
                            <button type="button" class="dvb-chip" class:active={filterStyle === st} onclick={() => toggleVoiceFacet('style', st)}>{st}</button>
                          {/each}
                        </div>
                      {/if}
                      <div class="dvb-voice-list">
                        {#if voicesLoading}
                          <p class="dvb-muted">Loading voices…</p>
                        {:else if voices.length === 0}
                          <p class="dvb-muted">No voices match the current filters.</p>
                        {:else}
                          {#each voices as v (v.voice_id)}
                            <div class="dvb-voice-item">
                              <button
                                type="button"
                                class="cui-icon-button"
                                aria-label="Preview {v.name}"
                                onclick={() => void togglePreview(v)}
                              >
                                {#if playingVoiceId === v.voice_id}<Pause size={13} />{:else}<Play size={13} />{/if}
                              </button>
                              <button type="button" class="dvb-voice-pick" onclick={() => assignVoice(member.character_id, v)}>
                                <strong>{v.name}</strong>
                                <span class="dvb-muted">{(v.tags ?? []).slice(0, 4).join(' · ') || v.provider || ''}</span>
                              </button>
                            </div>
                          {/each}
                        {/if}
                      </div>
                    </div>
                  {/if}
                </article>
              {/each}
            {/if}
          </div>
        {:else if editorTab === 'bible'}
          <div class="dvb-bible-form">
            <label class="dvb-field">
              <span>Genre Preset</span>
              <LucianSelect
                ariaLabel="Genre preset"
                options={GENRE_PRESETS}
                value={draftGenrePreset}
                onchange={(next) => (draftGenrePreset = String(next ?? ''))}
                disabled={readOnly}
              />
            </label>

            <label class="dvb-field">
              <span>Tone Notes</span>
              <textarea rows="3" bind:value={draftToneNotes} disabled={readOnly}></textarea>
            </label>

            <div class="dvb-field">
              <span>Glossary</span>
              {#each draftGlossary as row, i (row.key + i)}
                <div class="dvb-kv-row">
                  <input type="text" bind:value={row.key} disabled={readOnly} />
                  <input type="text" bind:value={row.value} disabled={readOnly} />
                  {#if !readOnly}
                    <button type="button" class="cui-icon-button" aria-label="Remove glossary term" onclick={() => (draftGlossary = draftGlossary.filter((_, idx) => idx !== i))}>
                      <Trash2 size={14} />
                    </button>
                  {/if}
                </div>
              {/each}
              {#if !readOnly}
                <div class="dvb-kv-row">
                  <input type="text" placeholder="Source term" bind:value={newGlossaryKey} />
                  <input type="text" placeholder="Vietnamese translation" bind:value={newGlossaryVal} />
                  <Button variant="secondary" size="sm" onclick={addGlossary}><Plus size={14} /></Button>
                </div>
              {/if}
            </div>

            <div class="dvb-field">
              <span>Honorific Pairs</span>
              {#each draftHonorifics as row, i (row.key + i)}
                <div class="dvb-kv-row">
                  <input type="text" bind:value={row.key} disabled={readOnly} />
                  <input type="text" bind:value={row.value} disabled={readOnly} />
                  {#if !readOnly}
                    <button type="button" class="cui-icon-button" aria-label="Remove honorific pair" onclick={() => (draftHonorifics = draftHonorifics.filter((_, idx) => idx !== i))}>
                      <Trash2 size={14} />
                    </button>
                  {/if}
                </div>
              {/each}
              {#if !readOnly}
                <div class="dvb-kv-row">
                  <input type="text" placeholder="A->B" bind:value={newHonorificKey} />
                  <input type="text" placeholder="anh - em" bind:value={newHonorificVal} />
                  <Button variant="secondary" size="sm" onclick={addHonorific}><Plus size={14} /></Button>
                </div>
              {/if}
            </div>

            <div class="dvb-field">
              <span>Forbidden Terms</span>
              <div class="dvb-chip-row">
                {#each draftForbidden as term (term)}
                  <span class="dvb-term-chip">
                    {term}
                    {#if !readOnly}
                      <button type="button" aria-label="Remove {term}" onclick={() => (draftForbidden = draftForbidden.filter((t) => t !== term))}>
                        <X size={11} />
                      </button>
                    {/if}
                  </span>
                {/each}
              </div>
              {#if !readOnly}
                <div class="dvb-kv-row">
                  <input type="text" placeholder="Add forbidden term…" bind:value={newForbiddenTerm} onkeydown={(e) => e.key === 'Enter' && (e.preventDefault(), addForbidden())} />
                  <Button variant="secondary" size="sm" onclick={addForbidden}><Plus size={14} /></Button>
                </div>
              {/if}
            </div>
          </div>
        {:else}
          <TitleSubtitleArchivePanel
            scopeKey={activeScope}
            items={titleSubtitles}
            {readOnly}
            onUpdated={() => activeScope && void loadTitleSubtitles(activeScope)}
            onEvolved={() => activeScope && void loadTitle(activeScope)}
          />
        {/if}
      {/if}
    </div>
  </div>
</section>

<style>
  .dvb-root { display: flex; flex-direction: column; gap: 18px; padding: 20px 24px; }
  .dvb-header { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: var(--cui-space-sm); padding-bottom: 14px; border-bottom: 1px solid color-mix(in srgb, var(--cui-line) 72%, transparent); }
  .dvb-title-group { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .dvb-title-group h2 { margin: 0; font-family: var(--cui-font-heading); font-size: 1.05rem; font-weight: 700; color: var(--cui-text-primary); }
  .dvb-sub, .dvb-muted { margin: 2px 0 0; font-size: var(--cui-text-xs); line-height: 1.45; color: var(--cui-text-secondary); }
  .dvb-error { margin: 0; font-size: var(--cui-text-xs); color: var(--cui-danger); }
  .dvb-header-actions, .dvb-active-actions { display: flex; align-items: center; gap: var(--cui-space-xs); }
  .dvb-layout { display: grid; grid-template-columns: minmax(250px, 300px) minmax(0, 1fr); gap: 20px; min-height: 440px; }
  @media (max-width: 900px) { .dvb-layout { grid-template-columns: 1fr; } }
  .dvb-sidebar { display: flex; flex-direction: column; gap: 10px; border-inline-end: 1px solid color-mix(in srgb, var(--cui-line) 75%, transparent); padding-inline-end: 16px; }
  .dvb-search-row { display: flex; align-items: center; gap: 8px; padding: 0 10px; height: 34px; border: 1px solid color-mix(in srgb, var(--cui-input-border) 70%, var(--cui-line)); border-radius: var(--cui-radius-md); background: var(--cui-input-bg, var(--cui-surface-2)); color: var(--cui-text-secondary); }
  .dvb-search-row:focus-within { border-color: var(--cui-primary); }
  .dvb-search-row input { flex: 1; border: 0; background: transparent; color: var(--cui-text-primary); font-size: var(--cui-text-xs); outline: none; }
  .dvb-chip-row, .dvb-facet-grid { display: flex; flex-wrap: wrap; gap: 6px; }
  .dvb-chip { padding: 4px 10px; border-radius: var(--cui-radius-full); border: 1px solid var(--cui-line); background: var(--cui-surface-2); color: var(--cui-text-secondary); font-size: 11.5px; font-weight: 500; cursor: pointer; transition: border-color 0.16s ease, color 0.16s ease, background-color 0.16s ease; }
  .dvb-chip:hover { color: var(--cui-text-primary); border-color: var(--cui-line-strong); }
  .dvb-chip.active { background: color-mix(in srgb, var(--cui-primary) 16%, transparent); border-color: var(--cui-primary); color: var(--cui-primary); font-weight: 600; }
  .dvb-title-list { display: flex; flex-direction: column; gap: 8px; max-height: 540px; overflow-y: auto; padding-right: 2px; }
  .dvb-title-card { display: flex; flex-direction: column; gap: 4px; text-align: left; padding: 11px 13px; border-radius: var(--cui-radius-md); border: 1px solid color-mix(in srgb, var(--cui-line) 85%, transparent); background: var(--cui-surface-2); color: var(--cui-text-primary); cursor: pointer; transition: border-color 0.16s ease, background-color 0.16s ease; }
  .dvb-title-card strong { font-size: 0.875rem; font-weight: 600; line-height: 1.3; }
  .dvb-title-card:hover { border-color: var(--cui-line-strong); background: color-mix(in srgb, var(--cui-surface-3) 80%, var(--cui-surface-2)); }
  .dvb-title-card.active { border-color: var(--cui-primary); background: color-mix(in srgb, var(--cui-primary) 11%, var(--cui-surface-2)); }
  .dvb-card-meta { font-size: 11px; color: var(--cui-text-secondary); }
  .dvb-main { display: flex; flex-direction: column; gap: 14px; min-width: 0; }
  .dvb-empty { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; max-width: 460px; margin: 0 auto; padding: 48px 24px; text-align: center; color: var(--cui-text-secondary); }
  .dvb-empty-icon { width: 44px; height: 44px; display: grid; place-items: center; border-radius: 10px; background: color-mix(in srgb, var(--cui-primary) 10%, var(--cui-surface-2)); border: 1px solid color-mix(in srgb, var(--cui-primary) 26%, var(--cui-line)); color: var(--cui-primary); }
  .dvb-empty strong { font-family: var(--cui-font-heading); font-size: 0.95rem; font-weight: 600; color: var(--cui-text-primary); }
  .dvb-empty p { margin: 0; font-size: 0.8125rem; line-height: 1.5; color: var(--cui-text-secondary); }
  .dvb-active-head { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: var(--cui-space-sm); }
  .dvb-active-info { display: flex; align-items: center; gap: var(--cui-space-sm); }
  .dvb-poster { width: 44px; height: 66px; object-fit: cover; border-radius: var(--cui-radius-sm); }
  .dvb-title-input { font-size: var(--cui-text-md); font-weight: 700; border: 1px solid transparent; border-radius: var(--cui-radius-sm); background: transparent; color: var(--cui-text-primary); padding: 2px 6px; }
  .dvb-title-input:focus { border-color: var(--cui-primary); background: var(--cui-surface-2); outline: none; }
  .dvb-badges { display: flex; gap: 6px; flex-wrap: wrap; margin-top: 2px; }
  .dvb-tabs { display: flex; gap: 6px; border-bottom: 1px solid var(--cui-line); padding-bottom: 6px; }
  .dvb-tab { display: inline-flex; align-items: center; gap: 6px; padding: 6px 12px; border: 0; border-radius: var(--cui-radius-md); background: transparent; color: var(--cui-text-secondary); font-size: var(--cui-text-sm); font-weight: 600; cursor: pointer; }
  .dvb-tab.active { background: color-mix(in srgb, var(--cui-primary) 16%, transparent); color: var(--cui-primary); }
  .dvb-cast-list, .dvb-bible-form { display: flex; flex-direction: column; gap: var(--cui-space-xs); }
  .dvb-cast-card { border: 1px solid var(--cui-line); border-radius: var(--cui-radius-md); background: var(--cui-surface-2); padding: 8px 10px; display: flex; flex-direction: column; gap: 8px; }
  .dvb-cast-row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .dvb-avatar { width: 38px; height: 38px; border-radius: 50%; object-fit: cover; flex: none; }
  .dvb-avatar-fallback { display: inline-grid; place-items: center; background: var(--cui-surface-3); font-size: 12px; font-weight: 700; color: var(--cui-text-secondary); }
  .dvb-cast-names { display: flex; flex-direction: column; gap: 2px; flex: 1; min-width: 140px; }
  .dvb-inline-input { border: 1px solid transparent; background: transparent; color: var(--cui-text-primary); font-weight: 600; font-size: var(--cui-text-sm); padding: 2px 4px; border-radius: var(--cui-radius-sm); }
  .dvb-inline-input:focus { border-color: var(--cui-primary); background: var(--cui-surface-1); outline: none; }
  .dvb-cast-controls { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .dvb-voice-btn { padding: 4px 10px; border-radius: var(--cui-radius-md); border: 1px solid var(--cui-line); background: var(--cui-surface-1); color: var(--cui-text-primary); font-size: var(--cui-text-xs); cursor: pointer; }
  .dvb-pitch { display: inline-flex; align-items: center; gap: 4px; font-size: 11px; color: var(--cui-text-secondary); }
  .dvb-pitch input { width: 68px; }
  .dvb-picker { border-top: 1px solid var(--cui-line); padding-top: 8px; display: flex; flex-direction: column; gap: 6px; }
  .dvb-picker-head { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  .dvb-voice-list { max-height: 200px; overflow-y: auto; display: flex; flex-direction: column; gap: 4px; }
  .dvb-voice-item { display: flex; align-items: center; gap: 6px; }
  .dvb-voice-pick { flex: 1; display: flex; flex-direction: column; text-align: left; border: 1px solid var(--cui-line); border-radius: var(--cui-radius-sm); background: var(--cui-surface-1); color: var(--cui-text-primary); padding: 4px 8px; cursor: pointer; }
  .dvb-field { display: flex; flex-direction: column; gap: 6px; font-size: var(--cui-text-xs); font-weight: 600; color: var(--cui-text-secondary); }
  .dvb-field textarea, .dvb-kv-row input { border: 1px solid var(--cui-line); border-radius: var(--cui-radius-sm); background: var(--cui-surface-2); color: var(--cui-text-primary); padding: 6px 8px; font-size: var(--cui-text-xs); }
  .dvb-kv-row { display: grid; grid-template-columns: 1fr 1fr auto; gap: 6px; align-items: center; }
  .dvb-term-chip { display: inline-flex; align-items: center; gap: 4px; padding: 2px 8px; border-radius: var(--cui-radius-full); background: color-mix(in srgb, var(--cui-danger) 14%, transparent); color: var(--cui-danger); font-size: 11px; }
  .dvb-term-chip button { border: 0; background: transparent; color: inherit; cursor: pointer; padding: 0; display: inline-flex; }
</style>
