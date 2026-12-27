<script lang="ts">
  import { CircleAlert, ShieldPlus, TriangleAlert } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { humanizeQualityRung, type RawSearchResult } from './resultUtils';

  interface Props {
    open: boolean;
    file: RawSearchResult | null;
    qualityRung: string;
    profileName: string;
    busy?: boolean;
    error?: string | null;
    onCancel: () => void;
    onGrabOnly: () => void;
    onAddAndGrab: () => void;
  }

  let {
    open,
    file,
    qualityRung,
    profileName,
    busy = false,
    error = null,
    onCancel,
    onGrabOnly,
    onAddAndGrab,
  }: Props = $props();

  const qualityLabel = $derived(humanizeQualityRung(qualityRung) || qualityRung);
  const releaseName = $derived(file?.name || file?.raw_title || 'Selected release');

  function handleClose() {
    if (busy) return;
    onCancel();
  }
</script>

<Modal
  {open}
  onClose={handleClose}
  size="sm"
  surface="flat"
  title="Add quality to profile?"
  accent="var(--cui-primary)"
  ariaLabel="Add quality to quality profile"
>
  <div class="qp-body">
    <div class="qp-lead">
      <TriangleAlert size={18} aria-hidden="true" class="qp-warn-icon" />
      <p>
        <strong>{qualityLabel}</strong> is not enabled in the
        <strong>{profileName}</strong> Quality Profile. Do you want to add it to
        <strong>{profileName}</strong> before grabbing this release?
      </p>
    </div>

    <div class="qp-meta">
      <span class="qp-meta-label">Release</span>
      <span class="qp-meta-value mono">{releaseName}</span>
    </div>

    <div class="qp-badges">
      <Badge tone="warning" size="xs" mono>{qualityLabel}</Badge>
      <Badge tone="info" size="xs">{profileName}</Badge>
    </div>

    {#if error}
      <div class="qp-error" role="alert">
        <CircleAlert size={15} aria-hidden="true" />
        <span>{error}</span>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="ghost" disabled={busy} onClick={handleClose}>Cancel</Button>
    <Button variant="ghost" disabled={busy} onClick={onGrabOnly}>No, grab only</Button>
    <Button variant="primary" loading={busy} disabled={busy} onClick={onAddAndGrab}>
      <ShieldPlus size={15} aria-hidden="true" />
      Yes, add &amp; grab
    </Button>
  {/snippet}
</Modal>

<style>
  .qp-body {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }
  .qp-lead {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-sm);
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }
  .qp-lead p {
    margin: 0;
  }
  .qp-lead strong {
    color: var(--cui-text-primary);
  }
  .qp-lead :global(.qp-warn-icon) {
    flex: none;
    margin-top: 2px;
    color: var(--cui-warning);
  }
  .qp-meta {
    display: grid;
    grid-template-columns: 64px minmax(0, 1fr);
    gap: var(--cui-space-xs);
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-line);
    align-items: baseline;
  }
  .qp-meta-label {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    color: var(--cui-text-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .qp-meta-value {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
    overflow-wrap: anywhere;
  }
  .qp-meta-value.mono {
    font-family: var(--cui-font-mono);
  }
  .qp-badges {
    display: flex;
    flex-wrap: wrap;
    gap: var(--cui-space-xxs);
  }
  .qp-error {
    display: flex;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid var(--cui-tone-danger-border);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }
</style>
