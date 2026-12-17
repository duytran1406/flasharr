<script lang="ts">
  import { resolve } from '$app/paths';
  import { Badge } from '@media-set/core-ui';
  import type { IncompleteCollectionDto } from '$lib/api/generated/IncompleteCollectionDto';

  interface Props {
    collections: IncompleteCollectionDto[];
  }

  let { collections }: Props = $props();
</script>

{#if collections.length > 0}
  <section class="finish-shelf bento-card" aria-label="Finish the Collection">
    <div class="bento-head cyan-accent">
      <span class="material-icons" aria-hidden="true">collections_bookmark</span>
      <h3>FINISH THE COLLECTION</h3>
      <Badge variant="primary" size="xs">{collections.length} FRANCHISES</Badge>
    </div>

    <div class="collection-rail">
      {#each collections as col (col.tmdb_collection_id)}
        <article class="franchise-card">
          <div class="franchise-head">
            <a
              href={resolve('/collection/[id]', { id: String(col.tmdb_collection_id) })}
              class="franchise-title"
            >
              {col.name}
            </a>
            <span class="franchise-count">
              {col.owned_count}/{col.total_parts} in library
            </span>
          </div>
          <div class="missing-chips">
            {#each col.missing_parts.slice(0, 3) as part (part.tmdb_id ?? part.title)}
              {#if part.tmdb_id}
                <a
                  href={resolve('/movie/[id]', { id: String(part.tmdb_id) })}
                  class="missing-part"
                  title={`Missing: ${part.title}`}
                >
                  <span class="material-icons" aria-hidden="true">add_circle_outline</span>
                  <span class="part-name">{part.title}</span>
                  {#if part.release_date}
                    <small>{part.release_date.slice(0, 4)}</small>
                  {/if}
                </a>
              {/if}
            {/each}
          </div>
        </article>
      {/each}
    </div>
  </section>
{/if}

<style>
  .finish-shelf {
    margin: 0 0 var(--cui-space-lg);
  }

  .collection-rail {
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 0.75rem;
    padding: 0.9rem 1rem;
  }

  .franchise-card {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.75rem 0.85rem;
    border-radius: var(--cui-radius-surface, 10px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-standard),
      transform var(--cui-duration-fast) var(--cui-ease-standard);
  }

  .franchise-card:hover {
    border-color: color-mix(in srgb, var(--cui-primary) 42%, var(--cui-glass-border));
    transform: translateY(-2px);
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
    font-size: 0.65rem;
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
    font-size: 0.72rem;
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

  .missing-part .material-icons {
    font-size: 0.9rem;
    color: var(--cui-primary);
    flex-shrink: 0;
  }

  .part-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .missing-part small {
    font-family: var(--cui-font-mono);
    font-size: 0.64rem;
    color: var(--cui-text-tertiary);
    flex-shrink: 0;
  }
</style>
