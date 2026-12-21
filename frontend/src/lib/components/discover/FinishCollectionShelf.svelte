<script lang="ts">
  import { ChevronDown, ChevronUp, CirclePlus, LibraryBig } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge } from '@media-set/core-ui';
  import type { IncompleteCollectionDto } from '$lib/api/generated/IncompleteCollectionDto';
  import { getPosterUrl } from '$lib/services/tmdb';

  interface Props {
    collections: IncompleteCollectionDto[];
  }

  let { collections }: Props = $props();
  let collapsed = $state(false);
</script>

{#if collections.length > 0}
  <section class="finish-shelf" aria-label="Finish the Collection">
    <div class="finish-head">
      <div class="head-left">
        <LibraryBig size={20} aria-hidden="true" color="var(--cui-primary)" />
        <h2>Finish the collection</h2>
        <Badge variant="primary" size="xs"
          >{collections.length} franchise{collections.length === 1 ? '' : 's'}</Badge
        >
      </div>
      <button
        type="button"
        class="shelf-toggle"
        aria-expanded={!collapsed}
        onclick={() => (collapsed = !collapsed)}
      >
        <span>{collapsed ? 'Expand' : 'Compact'}</span>
        {#if collapsed}<ChevronDown size={16} aria-hidden="true" />{:else}<ChevronUp
            size={16}
            aria-hidden="true"
          />{/if}
      </button>
    </div>

    {#if !collapsed}
      <div class="collection-rail">
        {#each collections as col (col.tmdb_collection_id)}
          {@const thumb = getPosterUrl(col.poster_path, 'w185')}
          <article class="franchise-card">
            {#if thumb}
              <a
                href={resolve('/collection/[id]', { id: String(col.tmdb_collection_id) })}
                class="franchise-poster"
                tabindex="-1"
                aria-hidden="true"
              >
                <img src={thumb} alt="" loading="lazy" />
              </a>
            {/if}
            <div class="franchise-body">
              <div class="franchise-head">
                <a
                  href={resolve('/collection/[id]', { id: String(col.tmdb_collection_id) })}
                  class="franchise-title"
                  title={col.name}
                >
                  {col.name}
                </a>
                <span class="franchise-count">
                  {col.owned_count}/{col.total_parts}
                </span>
              </div>
              <div class="missing-chips">
                {#each col.missing_parts.slice(0, 2) as part (part.tmdb_id ?? part.title)}
                  {#if part.tmdb_id}
                    <a
                      href={resolve('/movie/[id]', { id: String(part.tmdb_id) })}
                      class="missing-part"
                      title={`Missing: ${part.title}`}
                    >
                      <CirclePlus size={16} color="var(--cui-primary)" aria-hidden="true" />
                      <span class="part-name">{part.title}</span>
                      {#if part.release_date}
                        <small>{part.release_date.slice(0, 4)}</small>
                      {/if}
                    </a>
                  {/if}
                {/each}
                {#if col.missing_parts.length > 2}
                  <a
                    href={resolve('/collection/[id]', { id: String(col.tmdb_collection_id) })}
                    class="more-parts"
                  >
                    +{col.missing_parts.length - 2} more
                  </a>
                {/if}
              </div>
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  .finish-shelf {
    margin: 0 0 var(--cui-space-lg);
    background: var(--cui-glass);
    border: 1px solid var(--cui-glass-border);
    box-shadow: var(--cui-shadow-glass);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
  }

  h2 {
    margin: 0;
    font-family: var(--cui-font-mono);
    font-size: 0.78rem;
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--cui-text-primary);
  }
  .finish-head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    justify-content: space-between;
    padding: 0.65rem 0.95rem;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .head-left {
    flex-wrap: wrap;
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
  }

  .shelf-toggle {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 10px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs) var(--cui-font-mono);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    min-height: 32px;
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .shelf-toggle:hover {
    color: var(--cui-primary);
    border-color: color-mix(in srgb, var(--cui-primary) 40%, var(--cui-glass-border));
  }

  .collection-rail {
    position: relative;
    z-index: 1;
    display: flex;
    gap: 0.7rem;
    padding: 0.75rem 0.95rem;
    overflow-x: auto;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--cui-primary) 30%, transparent) transparent;
  }

  .franchise-card {
    flex: 0 0 min(300px, 82vw);
    display: flex;
    align-items: center;
    gap: 0.65rem;
    padding: 0.55rem 0.7rem;
    border-radius: 0;
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .franchise-poster {
    flex: 0 0 42px;
    width: 42px;
    height: 63px;
    border-radius: 0;
    overflow: hidden;
    background: var(--cui-surface-1);
    border: 1px solid var(--cui-glass-border);
  }

  .franchise-poster img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .franchise-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .franchise-card:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
  }

  .franchise-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .franchise-title {
    font-family: var(--cui-font-heading);
    font-size: 0.86rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    text-decoration: none;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .franchise-title:hover {
    color: var(--cui-primary);
  }

  .franchise-count {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .missing-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }

  .missing-part {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    max-width: 100%;
    padding: 0.25rem 0.55rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
    font-weight: 600;
    text-decoration: none;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .missing-part:hover {
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border-active);
  }

  .part-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .missing-part small {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .more-parts {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-primary);
    text-decoration: none;
    padding: 0.2rem 0.35rem;
  }
  @media (pointer: coarse) {
    .missing-part,
    .more-parts {
      min-height: var(--cui-touch-min);
      display: inline-flex;
      align-items: center;
    }
  }
</style>
