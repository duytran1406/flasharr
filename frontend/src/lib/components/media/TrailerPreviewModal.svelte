<script lang="ts">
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

<Modal
  {open}
  {onClose}
  maxWidth="920px"
  accent="var(--cui-primary)"
  ariaLabel={`${title} Official Trailer`}
>
  {#snippet header()}
    <div class="trailer-head">
      <div class="trailer-title-wrap">
        <span class="material-icons" aria-hidden="true">smart_display</span>
        <h3>{title} · Trailer</h3>
      </div>
      <button type="button" class="close-btn" aria-label="Close trailer" onclick={onClose}>
        <span class="material-icons" aria-hidden="true">close</span>
      </button>
    </div>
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
        <span class="material-icons" aria-hidden="true">videocam_off</span>
        <p>No official trailer key is indexed for this title yet.</p>
      </div>
    {/if}
  </div>
</Modal>

<style>
  .trailer-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    width: 100%;
    padding: 0.75rem 1rem;
    border-bottom: 1px solid var(--cui-glass-border);
  }

  .trailer-title-wrap {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
  }

  .trailer-title-wrap .material-icons {
    color: var(--cui-primary);
    font-size: 1.2rem;
  }

  .trailer-title-wrap h3 {
    margin: 0;
    font-size: var(--cui-text-sm);
    font-weight: 800;
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .close-btn {
    width: 36px;
    height: 36px;
    border-radius: var(--cui-radius-control, 8px);
    border: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-hover);
    color: var(--cui-text-secondary);
    display: grid;
    place-items: center;
    cursor: pointer;
  }

  .close-btn:hover {
    color: var(--cui-text-primary);
    border-color: var(--cui-glass-border-active);
  }

  .trailer-stage {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    background: var(--cui-surface-0);
    border-radius: 0 0 var(--cui-radius-card, 12px) var(--cui-radius-card, 12px);
    overflow: hidden;
  }

  .trailer-stage iframe {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
  }

  .trailer-empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.5rem;
    color: var(--cui-text-tertiary);
    padding: 2rem;
    text-align: center;
  }

  .trailer-empty .material-icons {
    font-size: 2rem;
    color: var(--cui-text-tertiary);
  }
</style>
