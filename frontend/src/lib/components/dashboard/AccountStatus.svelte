<script lang="ts">
  import { resolve } from '$app/paths';
  import { accountStore } from '$lib/stores/account.svelte';
  import { Badge } from '@media-set/core-ui';

  let account = $derived(accountStore.primaryFormatted);
  let isVip = $derived(accountStore.isVip);
</script>

<a href={resolve('/settings')} class="status-card-v5 card-account" class:card-warn={!isVip}>
  <div class="sc-head">
    <span class="material-icons sc-icon">{isVip ? 'verified_user' : 'warning_amber'}</span>
    <span class="sc-label">ACCOUNT STATUS</span>
  </div>
  <div class="sc-banner red-banner">
    <div class="banner-dots"></div>
    <div class="account-info">
      <div class="acc-email">{account.email}</div>
      <div class="acc-badges">
        <Badge text={account.rank} variant={isVip ? 'vip' : 'danger'} size="sm" />
        {#if !isVip}
          <Badge text="No VIP" variant="warning" size="xs" />
        {/if}
        <span class="acc-expiry">{account.expiry}</span>
      </div>
    </div>
  </div>
</a>

<style>
  .status-card-v5 {
    position: relative;
    display: flex;
    flex-direction: column;
    background: var(--cui-glass);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    border: 1px solid
      color-mix(in srgb, var(--card-accent, var(--cui-glass-border)) 30%, var(--cui-glass-border));
    border-radius: var(--cui-radius-md);
    overflow: hidden;
    text-decoration: none;
    color: inherit;
    transition:
      transform var(--cui-duration-base) var(--cui-ease-emphasized),
      border-color var(--cui-duration-base) var(--cui-ease-standard),
      box-shadow var(--cui-duration-slow) var(--cui-ease-standard);
    box-shadow: var(--cui-shadow-glass);
  }

  .status-card-v5:hover {
    transform: translateY(-3px);
    border-color: color-mix(in srgb, var(--card-accent) 70%, var(--cui-glass-border));
    box-shadow:
      var(--cui-shadow-glass),
      0 0 28px color-mix(in srgb, var(--card-accent) 25%, transparent);
  }

  .card-account {
    --card-accent: var(--cui-danger);
  }
  .card-account.card-warn {
    --card-accent: var(--cui-warning);
    border-color: color-mix(in srgb, var(--cui-warning) 20%, transparent);
  }

  .sc-head {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    padding: 0.55rem 0.85rem;
    flex-shrink: 0;
    position: relative;
    z-index: 2;
    border-bottom: 1px solid var(--cui-glass-border);
    background: var(--cui-surface-hover);
  }

  .sc-icon {
    font-size: 1rem;
    color: var(--card-accent);
    filter: drop-shadow(0 0 6px var(--card-accent));
  }

  .sc-label {
    font-size: 0.58rem;
    font-weight: 900;
    letter-spacing: 0.16em;
    color: var(--cui-text-tertiary);
    font-family: var(--cui-font-mono, monospace);
  }

  .sc-banner {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 0.75rem 0.9rem;
    gap: 0.5rem;
    flex: 1;
    min-height: 80px;
  }

  .banner-dots {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(
      circle,
      var(--card-accent, var(--cui-primary)) 1px,
      transparent 1px
    );
    background-size: 8px 8px;
    opacity: 0.035;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
    pointer-events: none;
  }

  .sc-banner::before {
    content: '';
    position: absolute;
    top: 0;
    left: 8%;
    right: 8%;
    height: 1px;
    background: var(--card-accent);
    opacity: 0.25;
  }

  .red-banner {
    background: linear-gradient(
      160deg,
      color-mix(in srgb, var(--cui-danger) 20%, transparent) 0%,
      color-mix(in srgb, var(--cui-danger) 7%, transparent) 55%,
      transparent 100%
    );
  }

  .account-info {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .acc-email {
    font-size: 0.8rem;
    color: var(--cui-text-primary);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .acc-badges {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  .acc-expiry {
    font-size: 0.65rem;
    color: var(--cui-text-secondary);
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
  }
</style>
