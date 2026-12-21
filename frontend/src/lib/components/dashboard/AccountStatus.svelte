<script lang="ts">
  import { ShieldCheck, TriangleAlert } from 'lucide-svelte';
  import { resolve } from '$app/paths';
  import { accountStore } from '$lib/stores/account.svelte';
  import { Badge } from '@media-set/core-ui';

  let account = $derived(accountStore.primaryFormatted);
  let isVip = $derived(accountStore.isVip);
</script>

<a href={resolve('/settings')} class="status-card-v5 card-account" class:card-warn={!isVip}>
  <div class="banner-dots" aria-hidden="true"></div>
  <div class="sc-head">
    <div class="sc-title-group">
      <span class="sc-icon-box" aria-hidden="true">
        {#if isVip}<ShieldCheck size={16} />{:else}<TriangleAlert size={16} />{/if}
      </span>
      <span class="sc-label">ACCOUNT STATUS</span>
    </div>
    <Badge text={account.rank} variant={isVip ? 'vip' : 'warning'} size="xs" />
  </div>

  <div class="sc-body">
    <div class="account-info">
      <div class="acc-email" title={account.email}>{account.email}</div>
      <div class="acc-badges">
        {#if !isVip}
          <Badge text="No VIP" variant="danger" size="xs" />
        {/if}
        <span class="acc-expiry">
          {#if account.expiry !== 'N/A'}
            Expires {account.expiry}
          {:else if isVip}
            VIP Direct Speed Active
          {:else if account.email === 'No Account'}
            Connect Fshare or Debrid
          {:else}
            Standard tier · Verify VIP
          {/if}
        </span>
      </div>
    </div>
  </div>
</a>

<style>
  .status-card-v5 {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.75rem;
    min-width: 0;
    min-height: 126px;
    padding: 0.85rem 1rem;
    background: linear-gradient(
      155deg,
      color-mix(in srgb, var(--card-accent, var(--cui-gold)) 11%, var(--cui-glass)) 0%,
      var(--cui-glass) 62%
    );
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid
      color-mix(in srgb, var(--card-accent, var(--cui-gold)) 30%, var(--cui-glass-border));
    border-left: 2px solid
      color-mix(in srgb, var(--card-accent, var(--cui-gold)) 75%, var(--cui-glass-border));
    border-radius: var(--cui-radius-xl);
    text-decoration: none;
    color: inherit;
    box-shadow: var(--cui-shadow-glass);
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-slow) var(--cui-ease-standard);
  }

  .status-card-v5:hover {
    transform: translateY(-2px);
    border-color: color-mix(in srgb, var(--card-accent) 68%, var(--cui-glass-border));
    border-left-color: var(--card-accent);
    box-shadow:
      var(--cui-shadow-glass),
      0 0 26px color-mix(in srgb, var(--card-accent) 22%, transparent);
  }

  .card-account {
    --card-accent: var(--cui-gold);
  }

  .card-account.card-warn {
    --card-accent: var(--cui-warning);
  }

  .banner-dots {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background-image: radial-gradient(
      circle,
      var(--card-accent, var(--cui-gold)) 1px,
      transparent 1px
    );
    background-size: 8px 8px;
    opacity: 0.045;
    mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
    -webkit-mask-image: linear-gradient(to left, var(--cui-surface-0) 0%, transparent 68%);
    pointer-events: none;
  }

  .sc-head {
    position: relative;
    z-index: var(--cui-z-base);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-width: 0;
    flex-shrink: 0;
  }

  .sc-title-group {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
  }

  .sc-icon-box {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    border-radius: var(--cui-radius-sm, 6px);
    background: color-mix(in srgb, var(--card-accent) 14%, var(--cui-surface-1));
    border: 1px solid color-mix(in srgb, var(--card-accent) 34%, var(--cui-glass-border));
  }

  .sc-icon-box :global(svg) {
    color: var(--card-accent);
    filter: drop-shadow(0 0 6px color-mix(in srgb, var(--card-accent) 45%, transparent));
  }

  .sc-label {
    font-size: 0.66rem;
    font-weight: 800;
    letter-spacing: 0.11em;
    text-transform: uppercase;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sc-body {
    position: relative;
    z-index: var(--cui-z-base);
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-width: 0;
  }

  .account-info {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    min-width: 0;
  }

  .acc-email {
    font-size: 0.86rem;
    line-height: 1.3;
    color: var(--cui-text-primary);
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .acc-badges {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.55rem;
    min-width: 0;
  }

  .acc-expiry {
    font-size: 0.7rem;
    line-height: 1.35;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
