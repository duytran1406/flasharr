<script lang="ts">
  import { ArrowRight, FolderOpen, Zap } from 'lucide-svelte';
  export type DownloadIntake = 'fshare' | 'torbox';

  interface Props {
    onPick: (intake: DownloadIntake) => void;
  }

  let { onPick }: Props = $props();

  const options: {
    key: DownloadIntake;
    title: string;
    badge: string;
    desc: string;
    icon: typeof Zap;
    tone: 'fshare' | 'torbox';
  }[] = [
    {
      key: 'fshare',
      title: 'Fshare Folder / Direct',
      badge: 'VIP HOST',
      desc: 'Open dedicated Fshare folder & direct file intake with priority and filename controls.',
      icon: FolderOpen,
      tone: 'fshare',
    },
    {
      key: 'torbox',
      title: 'TorBox Cloud',
      badge: 'DEBRID',
      desc: 'Queue an existing TorBox cloud download reference ID or cached debrid link.',
      icon: Zap,
      tone: 'torbox',
    },
  ];
</script>

<div class="chooser-grid">
  {#each options as option (option.key)}
    <button
      type="button"
      class="chooser-card"
      data-tone={option.tone}
      onclick={() => onPick(option.key)}
    >
      <div class="card-top">
        <span class="icon-wrap">
          <span class="icon"><option.icon size={20} aria-hidden="true" /></span>
        </span>
        <span class="badge">{option.badge}</span>
      </div>
      <span class="title">{option.title}</span>
      <span class="desc">{option.desc}</span>
      <span class="launch-row">
        <span>Open Intake</span>
        <span class="arrow"><ArrowRight size={18} aria-hidden="true" /></span>
      </span>
    </button>
  {/each}
</div>

<style>
  .chooser-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--cui-space-sm);
  }

  .chooser-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--cui-space-xs);
    min-height: var(--cui-touch-min);
    padding: var(--cui-space-md);
    background: var(--cui-surface-hover);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-lg);
    color: var(--cui-text-primary);
    cursor: pointer;
    transition:
      background var(--cui-duration-fast) var(--cui-ease-standard),
      border-color var(--cui-duration-fast) var(--cui-ease-standard);
    text-align: start;
  }

  @media (hover: hover) {
    .chooser-card:hover {
      border-color: var(--cui-glass-border-active);
      background: var(--cui-surface-focus);
    }

    .chooser-card[data-tone='torbox']:hover {
      border-color: color-mix(in srgb, var(--cui-secondary) 55%, transparent);
      background: color-mix(in srgb, var(--cui-secondary) 7%, transparent);
    }
  }
  .chooser-card:focus-visible {
    border-color: var(--cui-glass-border-active);
    background: var(--cui-surface-focus);
    box-shadow: var(--cui-glow-primary);
  }

  .card-top {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-xs);
  }

  .icon-wrap {
    width: 36px;
    height: 36px;
    border-radius: var(--cui-radius-md);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 28%, transparent);
  }

  .chooser-card[data-tone='torbox'] .icon-wrap {
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-secondary) 28%, transparent);
  }

  .icon {
    font-size: 1.2rem;
    color: var(--cui-primary);
  }

  .chooser-card[data-tone='torbox'] .icon {
    color: var(--cui-secondary);
  }

  .badge {
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    padding: 0.18rem 0.45rem;
    border-radius: var(--cui-radius-full);
    color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 12%, transparent);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 25%, transparent);
  }

  .chooser-card[data-tone='torbox'] .badge {
    color: var(--cui-secondary);
    background: color-mix(in srgb, var(--cui-secondary) 12%, transparent);
    border-color: color-mix(in srgb, var(--cui-secondary) 25%, transparent);
  }

  .title {
    font-size: var(--cui-text-sm);
    font-weight: 800;
    margin-top: 0.15rem;
  }

  .desc {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.45;
    flex: 1;
  }

  .launch-row {
    margin-top: 0.25rem;
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--cui-primary);
  }

  .chooser-card[data-tone='torbox'] .launch-row {
    color: var(--cui-secondary);
  }

  .arrow {
    font-size: 0.95rem;
  }

  @media (max-width: 560px) {
    .chooser-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
