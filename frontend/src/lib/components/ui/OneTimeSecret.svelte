<script lang="ts">
  /**
   * A secret the server returns once (the Sonarr/Radarr API key), with a copy
   * button and a note that it will not be shown again.
   */
  import { Button } from '@media-set/core-ui';

  interface Props {
    value: string;
    label?: string;
  }

  let { value, label = 'API key for Sonarr and Radarr' }: Props = $props();
  let copied = $state(false);

  async function copy() {
    try {
      await navigator.clipboard.writeText(value);
      copied = true;
    } catch {
      copied = false;
    }
  }
</script>

<div class="secret">
  <span class="label">{label}</span>
  <div class="row">
    <code>{value}</code>
    <Button variant="secondary" size="sm" icon={copied ? 'check' : 'content_copy'} onclick={copy}>
      {copied ? 'Copied' : 'Copy'}
    </Button>
  </div>
  <p class="note">
    Copy it now. It will not be shown again; if it is lost, rotate it in Settings → Accounts.
  </p>
</div>

<style>
  .secret {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .label {
    color: var(--cui-text-secondary);
    font-size: 0.72rem;
    letter-spacing: 0.07em;
    text-transform: uppercase;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  code {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    padding: 0.55rem 0.7rem;
    border: 1px solid var(--cui-input-border);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-input-bg);
    color: var(--cui-text-primary);
    font-family: 'JetBrains Mono', monospace;
    font-size: 0.82rem;
  }

  .note {
    margin: 0;
    color: var(--cui-warning);
    font-size: 0.8rem;
    line-height: 1.4;
  }
</style>
