<script lang="ts">
  import {
    CalendarCheck,
    CalendarDays,
    Check,
    CircleAlert,
    Copy,
    Eye,
    EyeOff,
    RefreshCw,
    SlidersHorizontal,
    X,
  } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import { resolve } from '$app/paths';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { fetchCalendarFeedToken } from '$lib/api/p0';
  import { toasts } from '$lib/stores/toasts';
  import { copyToClipboard } from '$lib/utils/clipboard';

  let icsPath = $state('');
  let loading = $state(false);
  let error = $state('');
  let revealUrl = $state(false);
  let copied = $state(false);
  let showFeedModal = $state(false);

  const fullIcsUrl = $derived.by(() => {
    if (!icsPath) return '';
    if (typeof window === 'undefined') return icsPath;
    return `${window.location.origin}${icsPath}`;
  });

  const displayUrl = $derived.by(() => {
    if (!fullIcsUrl) return '';
    if (revealUrl) return fullIcsUrl;
    const tokenIdx = fullIcsUrl.indexOf('token=');
    if (tokenIdx === -1) return fullIcsUrl;
    const prefix = fullIcsUrl.slice(0, tokenIdx + 10);
    return `${prefix}••••••••••••`;
  });

  async function loadFeedUrl() {
    loading = true;
    error = '';
    try {
      const res = await fetchCalendarFeedToken();
      icsPath = res.ics_path;
    } catch (err) {
      error =
        err instanceof Error
          ? err.message
          : 'Unable to load Calendar .ics feed URL. Retry when ready.';
    } finally {
      loading = false;
    }
  }

  async function handleCopy() {
    if (!fullIcsUrl) {
      await loadFeedUrl();
    }
    if (!fullIcsUrl) return;
    const ok = await copyToClipboard(fullIcsUrl);
    if (ok) {
      copied = true;
      toasts.success('Calendar .ics subscription URL copied to clipboard.');
      setTimeout(() => {
        copied = false;
      }, 2000);
    } else {
      toasts.error('Clipboard unavailable. Open Feed Details to reveal and copy manually.');
    }
  }

  onMount(() => {
    void loadFeedUrl();
  });
</script>

<article class="bento-card calendar-tile" aria-labelledby="calendar-feed-heading">
  <div class="tile-main">
    <span class="tile-icon-box" aria-hidden="true">
      <CalendarCheck size={16} aria-hidden="true" />
    </span>
    <div class="tile-copy">
      <div class="tile-title-row">
        <h3 id="calendar-feed-heading">Calendar iCal feed (.ics)</h3>
        <Badge
          variant={error ? 'danger' : fullIcsUrl ? 'success' : 'grey'}
          size="xs"
          noDot={!fullIcsUrl && !error}
        >
          {error ? 'Unavailable' : fullIcsUrl ? 'Read-Only Token Ready' : 'Loading…'}
        </Badge>
      </div>
      <div class="tile-pills">
        <span class="summary-pill">Apple · Google · Outlook</span>
        <span class="summary-pill">Upcoming Episodes &amp; Movies</span>
      </div>
    </div>
  </div>

  <div class="tile-actions">
    <Button variant="ghost" size="sm" {loading} disabled={loading} onclick={() => void handleCopy()}
      >{#if copied}<Check size={16} aria-hidden="true" />{:else}<Copy
          size={16}
          aria-hidden="true"
        />{/if}
      {copied ? 'Copied' : 'Copy .ics Link'}
    </Button>
    <Button
      variant="secondary"
      size="sm"
      onclick={() => {
        showFeedModal = true;
      }}
      ><SlidersHorizontal size={16} aria-hidden="true" />
      Feed Details
    </Button>
  </div>
</article>

<Modal
  open={showFeedModal}
  onClose={() => {
    showFeedModal = false;
  }}
  maxWidth="540px"
  accent="var(--cui-primary)"
  ariaLabel="Calendar iCal feed (.ics)"
>
  {#snippet header()}
    <div class="modal-title-wrap">
      <span class="modal-icon"><CalendarCheck size={18} aria-hidden="true" /></span>
      <div>
        <h3>Calendar iCal subscription (.ics)</h3>
        <p class="modal-sub">
          Subscribe in Apple Calendar, Google Calendar, or Outlook using this read-only signed URL.
        </p>
      </div>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close Calendar Feed dialog"
      onclick={() => {
        showFeedModal = false;
      }}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="modal-body">
    {#if error}
      <div class="feed-error" role="alert">
        <CircleAlert size={16} aria-hidden="true" />
        <span>{error}</span>
        <Button variant="ghost" size="sm" onclick={() => void loadFeedUrl()}
          ><RefreshCw size={16} aria-hidden="true" />
          Retry
        </Button>
      </div>
    {:else}
      <div class="field-group">
        <span class="field-label">Signed .ics Feed URL</span>
        <div class="url-box">
          <code class="mono">{displayUrl || 'Generating signed .ics subscription URL…'}</code>
          {#if fullIcsUrl}
            <button
              type="button"
              class="reveal-btn"
              aria-label={revealUrl ? 'Hide token in Calendar URL' : 'Reveal full Calendar URL'}
              title={revealUrl ? 'Hide token' : 'Reveal full URL'}
              onclick={() => (revealUrl = !revealUrl)}
            >
              {#if revealUrl}<EyeOff size={16} aria-hidden="true" />{:else}<Eye
                  size={16}
                  aria-hidden="true"
                />{/if}
            </button>
          {/if}
        </div>
        <span class="field-hint">
          Contains a read-only calendar token scoped strictly to release schedule events.
        </span>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="modal-footer-split">
      <Button variant="ghost" size="sm" href={resolve('/calendar')}
        ><CalendarDays size={16} aria-hidden="true" />
        Open Calendar
      </Button>
      <div class="footer-right">
        <Button
          variant="secondary"
          size="sm"
          {loading}
          disabled={loading}
          onclick={() => void handleCopy()}
          >{#if copied}<Check size={16} aria-hidden="true" />{:else}<Copy
              size={16}
              aria-hidden="true"
            />{/if}
          {copied ? 'Copied .ics Link' : 'Copy .ics Link'}
        </Button>
        <Button
          variant="primary"
          size="sm"
          onclick={() => {
            showFeedModal = false;
          }}
        >
          Done
        </Button>
      </div>
    </div>
  {/snippet}
</Modal>

<style>
  .calendar-tile {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm) var(--cui-space-md);
    padding: 14px 18px;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-line));
  }

  .tile-main {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    flex: 1 1 280px;
  }

  .tile-icon-box {
    width: 36px;
    height: 36px;
    border-radius: var(--cui-radius-card, 8px);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 34%, var(--cui-line));
    background: var(--cui-surface-1);
    color: var(--cui-primary);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .tile-copy {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    min-width: 0;
  }

  .tile-title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .tile-title-row h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .tile-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }

  .summary-pill {
    padding: 2px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    color: var(--cui-text-secondary);
    font: 600 var(--cui-text-xs)/1.3 var(--cui-font-mono);
  }

  .tile-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    margin-inline-start: auto;
    gap: 0.4rem;
  }

  .modal-title-wrap {
    display: flex;
    align-items: flex-start;
    gap: 0.6rem;
    min-width: 0;
  }

  .modal-icon {
    color: var(--cui-primary);
    font-size: var(--cui-text-xl);
    margin-top: 2px;
  }

  .modal-title-wrap h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-lg);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .modal-sub {
    margin: 3px 0 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
    line-height: 1.4;
  }

  .modal-body {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  .field-group {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .field-label {
    font: 700 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    color: var(--cui-text-secondary);
  }

  .field-hint {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-tertiary);
  }

  .url-box {
    min-height: 40px;
    display: flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.25rem 0.35rem 0.25rem 0.75rem;
    border-radius: var(--cui-radius-control);
    border: 1px solid var(--cui-line);
    background: var(--cui-input-bg);
  }

  .url-box code {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--cui-font-mono);
    font-size: var(--cui-text-xs);
    color: var(--cui-text-primary);
  }

  .reveal-btn {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    padding: 0;
    border: 1px solid var(--cui-line);
    border-radius: var(--cui-radius-sm);
    background: var(--cui-surface-2);
    color: var(--cui-text-secondary);
    cursor: pointer;
  }

  .reveal-btn:hover {
    color: var(--cui-primary);
    border-color: var(--cui-primary);
  }

  .reveal-btn:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  .feed-error {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.5rem;
    color: var(--cui-danger);
    font-size: var(--cui-text-xs);
  }

  .modal-footer-split {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: var(--cui-space-xs);
    width: 100%;
  }

  .footer-right {
    display: flex;
    align-items: center;
    gap: var(--cui-space-xs);
  }
</style>
