<script lang="ts">
  interface Props {
    url?: string | null;
    title: string;
    /** Placeholder icon when no poster exists. */
    placeholderIcon?: string;
    /** Fade the image in once loaded. */
    fadeIn?: boolean;
  }
  let { url = null, title, placeholderIcon = 'movie', fadeIn = true }: Props = $props();

  let loaded = $state(false);
  const visible = $derived(!fadeIn || !url || loaded);
</script>

{#if url}
  <img
    src={url}
    alt={title}
    loading="lazy"
    class="poster"
    class:is-visible={visible}
    onload={() => (loaded = true)}
  />
{:else}
  <div class="poster placeholder">
    <span class="material-icons">{placeholderIcon}</span>
  </div>
{/if}

<style>
  .poster {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    opacity: 0;
    transition: opacity var(--cui-duration-fast) ease-in-out;
  }
  .poster.is-visible {
    opacity: 1;
  }
  .poster.placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 1;
    color: var(--cui-text-tertiary);
    background: var(--cui-surface-hover);
  }
  .placeholder .material-icons {
    font-size: 2rem;
    opacity: 0.4;
  }
</style>
