<script lang="ts">
  import { VideoOff, X } from 'lucide-svelte';
  import { Modal } from '@media-set/core-ui';

  interface Props {
    open: boolean;
    title: string;
    youtubeKey: string | null;
    onClose: () => void;
  }

  let { open, title, youtubeKey, onClose }: Props = $props();

  const embedSrc = $derived(
    open && youtubeKey
      ? `https://www.youtube-nocookie.com/embed/${encodeURIComponent(youtubeKey)}?autoplay=1&rel=0&modestbranding=1`
      : null,
  );
</script>

<Modal {open} {onClose} maxWidth="920px" noPad ariaLabel={`${title} Official Trailer`}>
  {#snippet header()}
    <div>
      <h2 class="modal-title">Trailer</h2>
      <p class="modal-subtitle">{title}</p>
    </div>
    <button type="button" class="cui-icon-button" aria-label="Close trailer" onclick={onClose}>
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="trailer-stage">
    {#if embedSrc}
      <iframe
        src={embedSrc}
        title={`${title} Official Trailer`}
        allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture"
        allowfullscreen
      ></iframe>
    {:else}
      <div class="trailer-empty">
        <VideoOff size={24} aria-hidden="true" />
        <p>No official trailer is available for this title.</p>
      </div>
    {/if}
  </div>
</Modal>

<style>
  .trailer-stage {
    aspect-ratio: 16 / 9;
    background: var(--cui-surface-0);
  }
  iframe {
    display: block;
    width: 100%;
    height: 100%;
    border: 0;
  }
  .trailer-empty {
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--cui-space-xs);
    height: 100%;
    padding: var(--cui-space-md);
    color: var(--cui-text-secondary);
    text-align: center;
  }
</style>
