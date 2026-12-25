<script lang="ts">
  import { ChevronDown, ChevronUp, CirclePlus, LibraryBig } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { Badge, MediaShelf } from '@media-set/core-ui';
  import type { IncompleteCollectionDto } from '$lib/api/generated/IncompleteCollectionDto';
  import { getPosterUrl } from '$lib/services/tmdb';

  interface Props {
    collections: IncompleteCollectionDto[];
  }

  let { collections }: Props = $props();
  let collapsed = $state(false);
</script>

{#if collections.length > 0}
  <div class="finish-shelf">
    <MediaShelf
      title="Finish the collection"
      items={collapsed ? [] : collections}
      keyExtractor={(col) => col.tmdb_collection_id}
    >
      {#snippet heading()}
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
            class="shelf-toggle cui-button"
            data-variant="ghost"
            aria-expanded={!collapsed}
            onclick={() => (collapsed = !collapsed)}
          >
            <span>{collapsed ? 'Expand' : 'Collapse'}</span>
            {#if collapsed}<ChevronDown size={16} aria-hidden="true" />{:else}<ChevronUp
                size={16}
                aria-hidden="true"
              />{/if}
          </button>
        </div>
      {/snippet}
      {#snippet card(col)}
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
      {/snippet}
    </MediaShelf>
  </div>
{/if}

<style>
  .finish-shelf {
    margin-block-end: var(--cui-space-lg);
    padding-block-end: var(--cui-space-md);
    border-bottom: 1px solid var(--cui-glass-border);
    --shelf-width: min(312px, 100cqi);
    --shelf-inset: 0px;
  }
  .finish-head,
  .head-left,
  .franchise-head,
  .missing-chips,
  .missing-part,
  .more-parts {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
    min-width: 0;
  }
  .finish-head,
  .head-left,
  .missing-chips {
    flex-wrap: wrap;
  }
  .finish-head,
  .franchise-head {
    justify-content: space-between;
  }
  .finish-head {
    flex: 1 1 240px;
  }
  h2 {
    margin: 0;
    font: 700 var(--cui-text-xl)/1.3 var(--cui-font-heading);
    color: var(--cui-text-primary);
  }
  .franchise-card {
    display: flex;
    min-width: 0;
    gap: var(--cui-space-sm);
    padding-inline-end: var(--cui-space-md);
  }
  .franchise-poster {
    flex: 0 0 68px;
  }
  .franchise-poster img {
    display: block;
    width: 100%;
    aspect-ratio: 2 / 3;
    object-fit: cover;
    border-radius: var(--cui-radius-card);
  }
  .franchise-body {
    flex: 1;
    min-width: 0;
  }
  .franchise-head {
    margin-block-end: var(--cui-space-xs);
  }
  .franchise-title,
  .part-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .franchise-title {
    color: var(--cui-text-primary);
    font-size: var(--cui-text-sm);
    font-weight: 600;
  }
  .franchise-count,
  .missing-part small {
    color: var(--cui-text-tertiary);
    font: var(--cui-text-xs) var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
  a {
    text-decoration: none;
  }
  .missing-chips {
    gap: var(--cui-space-xxs) var(--cui-space-sm);
  }
  .missing-part,
  .more-parts {
    font-size: var(--cui-text-xs);
    min-height: 24px;
    color: var(--cui-text-secondary);
  }
  .missing-part :global(svg) {
    flex: none;
  }
  .more-parts {
    color: var(--cui-primary);
  }
  @media (hover: hover) {
    a:hover {
      color: var(--cui-primary);
    }
  }
  @media (pointer: coarse) {
    .missing-part,
    .more-parts {
      min-height: var(--cui-touch-min);
    }
  }
</style>
