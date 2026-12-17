<script lang="ts">
  import { Modal } from '@media-set/core-ui';
  import AddDownloadSourceChooser from './AddDownloadSourceChooser.svelte';
  import FshareManualAddModal from '$lib/components/fshare/FshareManualAddModal.svelte';
  import TorboxManualAddModal from './TorboxManualAddModal.svelte';

  type IntakeSource = 'fshare' | 'torbox';

  interface Props {
    isOpen?: boolean;
    onClose?: () => void;
  }

  let { isOpen = $bindable(false), onClose }: Props = $props();

  let fshareOpen = $state(false);
  let torboxOpen = $state(false);
  let returnFocus = $state<HTMLElement | null>(null);
  let wasOpen = $state(false);

  // Remember what had focus when the chooser opened, to restore it on close.
  $effect(() => {
    if (isOpen && !wasOpen) {
      returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    }
    wasOpen = isOpen;
  });

  function restoreFocus() {
    returnFocus?.focus?.();
    returnFocus = null;
  }

  function closeAll() {
    isOpen = false;
    fshareOpen = false;
    torboxOpen = false;
    restoreFocus();
    onClose?.();
  }

  /** Swap the chooser for the picked intake modal. */
  function pick(source: IntakeSource) {
    isOpen = false;
    if (source === 'fshare') fshareOpen = true;
    if (source === 'torbox') torboxOpen = true;
  }

  function closeIntake(source: IntakeSource) {
    if (source === 'fshare') fshareOpen = false;
    if (source === 'torbox') torboxOpen = false;
    restoreFocus();
    onClose?.();
  }
</script>

<Modal
  open={isOpen}
  onClose={closeAll}
  maxWidth="720px"
  accent="var(--cui-primary)"
  ariaLabel="Choose download source"
>
  {#snippet header()}
    <div class="title-row">
      <span class="material-icons icon">add_circle</span>
      <h2>Add Download</h2>
    </div>
    <button class="close-btn" aria-label="Close" onclick={closeAll}
      ><span class="material-icons">close</span></button
    >
  {/snippet}

  <div class="intro">
    <p>Pick the intake: Flasharr queues direct downloads and TorBox debrid.</p>
  </div>
  <AddDownloadSourceChooser onPick={pick} />
</Modal>

<FshareManualAddModal open={fshareOpen} onClose={() => closeIntake('fshare')} />
<TorboxManualAddModal open={torboxOpen} onClose={() => closeIntake('torbox')} />

<style>
  .title-row {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }
  .icon {
    color: var(--cui-primary);
    font-size: 1.3rem;
  }
  h2 {
    font-size: 1.05rem;
    font-weight: 800;
    color: var(--cui-text-primary);
    margin: 0;
  }
  .intro p {
    margin: 0 0 1rem;
    color: var(--cui-text-secondary);
    font-size: 0.82rem;
    line-height: 1.5;
  }
  .close-btn {
    background: transparent;
    border: none;
    color: var(--cui-text-tertiary);
    cursor: pointer;
    padding: 0.5rem;
    border-radius: 8px;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      color var(--cui-duration-fast) var(--cui-ease-standard);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .close-btn:hover {
    background: var(--cui-surface-hover);
    color: var(--cui-text-primary);
  }
</style>
