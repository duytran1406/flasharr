<!-- Lucian UX/UI Prompt #015 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#015 -->
<!-- Lucian UX/UI Prompt #433 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#433 -->
<script lang="ts">
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { api } from '$lib/api/client';
  import { libraryWrite } from '$lib/stores/library-write.svelte';
  import type { LibraryKindDto } from '$lib/api/generated/LibraryKindDto';
  import type { AddTitleRequest } from '$lib/api/generated/AddTitleRequest';
  import type { QualityProfileDto } from '$lib/api/generated/QualityProfileDto';

  /**
   * Props for AddDialog component.
   * @property open - Whether the dialog is visible
   * @property kind - Library kind: 'series' or 'movies'
   * @property tmdbId - TMDB ID (for movies)
   * @property tvdbId - TVDB ID (for series)
   * @property title - Display title
   * @property onClose - Callback when dialog closes
   */
  interface Props {
    open: boolean;
    kind: LibraryKindDto;
    tmdbId?: number | null;
    tvdbId?: number | null;
    title?: string;
    onClose: () => void;
  }

  interface ProfileCardOption {
    key: string;
    id: bigint | null;
    name: string;
    summary: string;
    tag?: string;
  }

  const DEFAULT_PROFILE_OPTION: ProfileCardOption = {
    key: 'default',
    id: null,
    name: 'Default Profile',
    summary: 'Uses engine default quality tier',
    tag: 'Auto',
  };

  let { open, kind, tmdbId = null, tvdbId = null, title = '', onClose }: Props = $props();

  let monitored = $state(true);
  let searchOnAdd = $state(true);
  let seasonFolder = $state(true);
  let rootFolderId = $state<bigint | null>(null);
  let qualityProfileId = $state<bigint | null>(null);
  let loadedProfiles = $state<QualityProfileDto[]>([]);
  let tags = $state<string[]>([]);
  let tagInput = $state('');

  let profileGroupEl = $state<HTMLDivElement | null>(null);
  let frameTop = $state(0);
  let frameH = $state(0);
  let frameReady = $state(false);
  let frameAnimated = $state(false);

  const profileOptions = $derived<ProfileCardOption[]>([
    DEFAULT_PROFILE_OPTION,
    ...loadedProfiles.map((p) => ({
      key: String(p.id),
      id: BigInt(p.id),
      name: p.name,
      summary:
        p.items.length > 0
          ? `${p.items.slice(0, 3).join(' · ')}${p.items.length > 3 ? ` +${p.items.length - 3}` : ''}`
          : 'Custom quality tier',
    })),
  ]);

  const selectedProfileKey = $derived(
    qualityProfileId === null ? 'default' : String(qualityProfileId),
  );

  const selectedProfileOption = $derived(
    profileOptions.find((o) => o.key === selectedProfileKey) ?? DEFAULT_PROFILE_OPTION,
  );

  function syncFrame(animate: boolean) {
    if (!profileGroupEl) return;
    const activeBtn =
      profileGroupEl.querySelector<HTMLButtonElement>(
        `button[data-profile-key="${selectedProfileKey}"]`,
      ) ?? profileGroupEl.querySelector<HTMLButtonElement>('button[data-profile-key]');
    if (!activeBtn) return;

    frameAnimated = animate;
    frameTop = activeBtn.offsetTop;
    frameH = activeBtn.offsetHeight;
    frameReady = frameH > 0;

    if (!animate) {
      requestAnimationFrame(() => {
        frameAnimated = true;
      });
    }
  }

  function selectProfile(opt: ProfileCardOption, focusTarget = false) {
    qualityProfileId = opt.id;
    queueMicrotask(() => {
      syncFrame(true);
      if (focusTarget && profileGroupEl) {
        profileGroupEl
          .querySelector<HTMLButtonElement>(`button[data-profile-key="${opt.key}"]`)
          ?.focus();
      }
    });
  }

  function handleProfileKeydown(event: KeyboardEvent, index: number) {
    const len = profileOptions.length;
    if (len === 0) return;
    let delta = 0;
    if (event.key === 'ArrowDown' || event.key === 'ArrowRight') delta = 1;
    else if (event.key === 'ArrowUp' || event.key === 'ArrowLeft') delta = -1;
    if (delta !== 0) {
      event.preventDefault();
      const next = profileOptions[(index + delta + len) % len];
      selectProfile(next, true);
    }
  }

  $effect(() => {
    if (!open) {
      frameReady = false;
      return;
    }

    monitored = true;
    searchOnAdd = true;
    seasonFolder = true;
    rootFolderId = null;
    qualityProfileId = null;
    tags = [];
    tagInput = '';

    let cancelled = false;
    void api
      .get<QualityProfileDto[]>('/api/arr/config/quality-profiles', { skipSessionRedirect: true })
      .then((profiles) => {
        if (!cancelled && Array.isArray(profiles)) {
          loadedProfiles = profiles;
        }
      })
      .catch(() => {
        if (!cancelled) {
          loadedProfiles = [];
        }
      });

    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    void [open, selectedProfileKey, profileOptions.length];
    if (!open || !profileGroupEl) return;
    syncFrame(frameReady);

    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(() => {
      syncFrame(false);
    });
    observer.observe(profileGroupEl);
    return () => {
      observer.disconnect();
    };
  });

  function addTag() {
    const tag = tagInput.trim();
    if (tag && !tags.includes(tag)) {
      tags = [...tags, tag];
      tagInput = '';
    }
  }

  function removeTag(tag: string) {
    tags = tags.filter((t) => t !== tag);
  }

  async function handleAdd() {
    const body: AddTitleRequest = {
      tmdb_id: tmdbId,
      tvdb_id: tvdbId,
      root_folder_id: rootFolderId,
      quality_profile_id: qualityProfileId,
      monitored,
      tags,
      season_folder: seasonFolder,
      search_on_add: searchOnAdd,
    };

    const result = await libraryWrite.addTitle(kind, body);
    if (result) onClose();
  }
</script>

<Modal {open} {onClose} ariaLabel="Add title" maxWidth="480px">
  {#snippet header()}
    <div class="header-lead">
      <span class="modal-icon material-icons" aria-hidden="true">add_circle</span>
      <h2 class="modal-title">Add {kind === 'series' ? 'Series' : 'Movie'}</h2>
    </div>
    <button type="button" class="close-btn" aria-label="Close" onclick={onClose}>
      <span class="material-icons" aria-hidden="true">close</span>
    </button>
  {/snippet}

  {#if title}
    <p class="title-display">{title}</p>
  {/if}

  <div class="profile-section">
    <div class="section-head">
      <span class="label">Quality Profile</span>
      <span class="u015-cta" aria-live="polite">{selectedProfileOption.name}</span>
    </div>
    <div bind:this={profileGroupEl} class="u015-grp" role="radiogroup" aria-label="Quality profile">
      <span
        class="u015-frame"
        class:is-ready={frameReady}
        class:no-anim={!frameAnimated}
        aria-hidden="true"
        style:--top={`${frameTop}px`}
        style:--h={`${frameH}px`}
      ></span>
      {#each profileOptions as opt, idx (opt.key)}
        <button
          type="button"
          role="radio"
          data-profile-key={opt.key}
          class="u015-opt"
          aria-checked={selectedProfileKey === opt.key}
          tabindex={selectedProfileKey === opt.key ? 0 : -1}
          onclick={() => selectProfile(opt)}
          onkeydown={(e) => handleProfileKeydown(e, idx)}
        >
          <span class="u015-dot" aria-hidden="true"></span>
          <span class="u015-txt">
            <span class="u015-name">
              {opt.name}
              {#if opt.tag}
                <span class="u015-tag">{opt.tag}</span>
              {/if}
            </span>
            <span class="u015-sub">{opt.summary}</span>
          </span>
        </button>
      {/each}
    </div>
  </div>

  <div class="form-grid">
    <label class="u433-row form-row">
      <span class="label">Monitored</span>
      <input class="u433-in" type="checkbox" bind:checked={monitored} />
      <span class="u433-cb" aria-hidden="true">
        <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
      </span>
    </label>

    {#if kind === 'series'}
      <label class="u433-row form-row">
        <span class="label">Season folders</span>
        <input class="u433-in" type="checkbox" bind:checked={seasonFolder} />
        <span class="u433-cb" aria-hidden="true">
          <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
        </span>
      </label>
    {/if}

    <label class="u433-row form-row">
      <span class="label">Search on add</span>
      <input class="u433-in" type="checkbox" bind:checked={searchOnAdd} />
      <span class="u433-cb" aria-hidden="true">
        <svg viewBox="0 0 24 24"><path d="m5.5 12.5 4 4 9-9.5" /></svg>
      </span>
    </label>
  </div>

  <div class="tags-section">
    <span class="label">Tags</span>
    <div class="tag-input-row">
      <input
        bind:value={tagInput}
        onkeydown={(e) => e.key === 'Enter' && addTag()}
        placeholder="Add tag..."
        aria-label="New tag"
      />
      <Button variant="ghost" size="sm" onclick={addTag} disabled={!tagInput.trim()}>Add</Button>
    </div>
    {#if tags.length > 0}
      <div class="tag-list">
        {#each tags as tag (tag)}
          <span class="tag-wrap">
            <Badge variant="primary" size="xs">{tag}</Badge>
            <button
              type="button"
              class="tag-remove"
              onclick={() => removeTag(tag)}
              aria-label="Remove {tag}"
            >
              <span class="material-icons" aria-hidden="true">close</span>
            </button>
          </span>
        {/each}
      </div>
    {/if}
  </div>

  <p class="hint">Root folder uses the configured engine default if not specified.</p>

  {#snippet footer()}
    <div class="modal-actions">
      <Button variant="ghost" size="sm" onclick={onClose} disabled={libraryWrite.busy}>
        Cancel
      </Button>
      <Button
        variant="primary"
        size="sm"
        icon="add"
        onclick={handleAdd}
        disabled={libraryWrite.busy}
        loading={libraryWrite.busy}
      >
        Add {kind === 'series' ? 'Series' : 'Movie'}
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .header-lead {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }

  .modal-title {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 800;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--cui-text-primary);
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: 1.3rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
  }

  .title-display {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-base);
    font-weight: 700;
    color: var(--cui-text-primary);
    margin: 0 0 var(--cui-space-md) 0;
  }

  /* Lucian #015 spring-gliding radio cards */
  .profile-section {
    margin-bottom: var(--cui-space-md);
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
    margin-bottom: var(--cui-space-xs);
  }

  .u015-cta {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
  }

  .u015-grp {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }

  .u015-frame {
    position: absolute;
    left: 0;
    right: 0;
    top: var(--top, 0px);
    height: var(--h, 0px);
    pointer-events: none;
    z-index: 2;
    opacity: 0;
    box-shadow:
      inset 0 0 0 1.5px var(--cui-primary),
      var(--cui-glow-primary);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--cui-primary) 12%, transparent),
      transparent 72%
    );
    transition:
      top 0.55s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      height 0.55s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      opacity var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .u015-frame.is-ready {
    opacity: 1;
  }

  .u015-frame.no-anim {
    transition: none;
  }

  .u015-opt {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: var(--cui-space-sm);
    width: 100%;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-1);
    color: var(--cui-text-primary);
    text-align: left;
    cursor: pointer;
    transition:
      transform 0.4s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1)),
      border-color var(--cui-duration-fast) var(--cui-ease-emphasized),
      background var(--cui-duration-fast) var(--cui-ease-emphasized);
  }

  .u015-opt:hover {
    background: var(--cui-surface-2);
    border-color: color-mix(in srgb, var(--cui-text-primary) 20%, var(--cui-glass-border));
  }

  .u015-opt:active {
    transform: scale(0.985);
  }

  .u015-opt[aria-checked='true'] {
    border-color: var(--cui-glass-border-active);
  }

  .u015-dot {
    position: relative;
    width: 20px;
    height: 20px;
    flex: none;
    border-radius: var(--cui-radius-full);
    box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--cui-text-primary) 24%, transparent);
    transition: box-shadow var(--cui-duration-base) var(--cui-ease-emphasized);
  }

  .u015-dot::after {
    content: '';
    position: absolute;
    inset: 4px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-primary);
    transform: scale(0);
    transition: transform 0.45s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u015-opt[aria-checked='true'] .u015-dot {
    box-shadow: inset 0 0 0 2px var(--cui-primary);
  }

  .u015-opt[aria-checked='true'] .u015-dot::after {
    transform: scale(1);
  }

  .u015-txt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .u015-name {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .u015-tag {
    padding: 2px 6px;
    background: color-mix(in srgb, var(--cui-primary) 14%, transparent);
    border: 1px solid var(--cui-glass-border-active);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .u015-sub {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .form-grid {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    margin-bottom: var(--cui-space-md);
  }

  .form-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: var(--cui-space-xs) var(--cui-space-sm);
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
    cursor: pointer;
    -webkit-user-select: none;
    user-select: none;
  }

  .label {
    font-family: var(--cui-font-mono);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
  }

  /* Lucian #433 bouncy SVG stroke-draw checkbox */
  .u433-in {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }

  .u433-cb {
    position: relative;
    flex: none;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    color: var(--cui-surface-0);
    box-shadow: inset 0 0 0 1.75px color-mix(in srgb, var(--cui-text-primary) 22%, transparent);
    transition:
      background-color var(--cui-duration-fast) var(--cui-ease-emphasized),
      box-shadow var(--cui-duration-fast) var(--cui-ease-emphasized),
      transform var(--cui-duration-instant) var(--cui-ease-emphasized);
  }

  .u433-row:hover .u433-cb {
    box-shadow: inset 0 0 0 1.75px color-mix(in srgb, var(--cui-text-primary) 42%, transparent);
  }

  .u433-row:active .u433-cb {
    transform: scale(0.88);
  }

  .u433-cb svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .u433-cb path {
    stroke-dasharray: 22;
    stroke-dashoffset: 22;
    transition: stroke-dashoffset 0.12s var(--cui-ease-emphasized);
  }

  .u433-in:checked + .u433-cb {
    background: var(--cui-primary);
    box-shadow: inset 0 0 0 1.75px var(--cui-primary);
    animation: u433-bounce 0.5s var(--cui-ease-spring, cubic-bezier(0.34, 1.45, 0.64, 1));
  }

  .u433-in:checked + .u433-cb path {
    stroke-dashoffset: 0;
    transition: stroke-dashoffset 0.32s var(--cui-ease-emphasized) 0.08s;
  }

  .u433-in:focus-visible + .u433-cb {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
  }

  @keyframes u433-bounce {
    0% {
      transform: scale(0.8);
    }
    45% {
      transform: scale(1.14);
    }
    100% {
      transform: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u015-frame,
    .u015-opt,
    .u015-dot::after {
      transition: none;
    }
    .u433-in:checked + .u433-cb {
      animation: none;
    }
  }

  .tags-section {
    margin-bottom: var(--cui-space-md);
  }

  .tag-input-row {
    display: flex;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-xs);
  }

  .tag-input-row input {
    flex: 1;
    min-width: 0;
    min-height: var(--cui-touch-min);
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-sm);
    color: var(--cui-text-primary);
    padding: 0.5rem 0.75rem;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-sm);
    transition: border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .tag-input-row input:focus {
    border-color: var(--cui-glass-border-active);
    box-shadow: var(--cui-glow-primary);
    outline: none;
  }

  .tag-list {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    margin-top: var(--cui-space-sm);
  }

  .tag-wrap {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .tag-remove {
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 3px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .tag-remove:hover {
    color: var(--cui-danger);
    border-color: color-mix(in srgb, var(--cui-danger) 45%, var(--cui-glass-border));
  }

  .tag-remove .material-icons {
    font-size: 13px;
  }

  .hint {
    color: var(--cui-text-tertiary);
    font-size: var(--cui-text-xs);
    margin: 0;
  }
</style>
