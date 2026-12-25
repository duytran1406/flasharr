<script lang="ts">
  import {
    Bell,
    BellRing,
    CircleAlert,
    CircleCheck,
    CirclePause,
    CirclePlay,
    Megaphone,
    MessagesSquare,
    Plus,
    Send,
    SlidersHorizontal,
    Trash2,
    TriangleAlert,
    Webhook,
    X,
  } from 'lucide-svelte';
  import { Badge, Button, Modal } from '@media-set/core-ui';
  import { sendAlertTest } from '$lib/api/p0';
  import type { PluginDto } from '$lib/api/generated/PluginDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
  import { toasts } from '$lib/stores/toasts';
  import { extractAlertTriggers } from './settingsUxHelpers';

  interface Props {
    plugins: PluginDto[];
    instances: PluginInstanceDto[];
    statuses?: Record<string, ProviderStatusDto>;
    onOpenAdd: (slug: string) => void;
    onOpenEdit: (instance: PluginInstanceDto) => void;
    onToggleEnabled: (instance: PluginInstanceDto) => void;
    onRequestDelete: (instance: PluginInstanceDto) => void;
  }

  let {
    plugins,
    instances,
    statuses = {},
    onOpenAdd,
    onOpenEdit,
    onToggleEnabled,
    onRequestDelete,
  }: Props = $props();

  const ALERT_CHANNELS = [
    {
      slug: 'discord',
      name: 'Discord Webhook',
      icon: MessagesSquare,
      summary: 'Rich embeds with release score breakdowns, quality badges, and poster thumbnails.',
    },
    {
      slug: 'telegram',
      name: 'Telegram Bot',
      icon: Send,
      summary: 'Instant Telegram chat messages on grab, library import, upgrade, or failure.',
    },
    {
      slug: 'ntfy',
      name: 'ntfy Push',
      icon: BellRing,
      summary: 'Self-hosted or ntfy.sh mobile push alerts with priority tags.',
    },
    {
      slug: 'webhook',
      name: 'Generic JSON Webhook',
      icon: Webhook,
      summary: 'Structured JSON POST payloads for Home Assistant, Gotify, Apprise, or n8n.',
    },
  ] as const;

  const ALERT_SLUGS = new Set<string>(ALERT_CHANNELS.map((c) => c.slug));
  const alertInstances = $derived(instances.filter((i) => ALERT_SLUGS.has(i.plugin)));

  let showChannelPicker = $state(false);
  let sendingTestIds = $state<Record<string, boolean>>({});
  let testFeedback = $state<Record<string, { ok: boolean; message: string }>>({});

  function channelIconFor(slug: string) {
    return ALERT_CHANNELS.find((c) => c.slug === slug)?.icon ?? Megaphone;
  }

  function pickChannel(slug: string) {
    showChannelPicker = false;
    onOpenAdd(slug);
  }

  async function handleSendTest(instance: PluginInstanceDto) {
    sendingTestIds = { ...sendingTestIds, [instance.id]: true };
    try {
      const res = await sendAlertTest(instance.id);
      testFeedback = {
        ...testFeedback,
        [instance.id]: { ok: res.ok, message: res.message },
      };
      if (res.ok) {
        toasts.success(`${instance.name}: ${res.message}`);
      } else {
        toasts.error(`${instance.name}: ${res.message}`);
      }
    } catch (err) {
      const msg =
        err instanceof Error
          ? err.message
          : 'Test notification failed. Verify your endpoint URL or bot token.';
      testFeedback = {
        ...testFeedback,
        [instance.id]: { ok: false, message: msg },
      };
      toasts.error(`${instance.name}: ${msg}`);
    } finally {
      sendingTestIds = { ...sendingTestIds, [instance.id]: false };
    }
  }
</script>

<section class="connect-cluster" aria-labelledby="outbound-alerts-heading">
  <header class="section-header">
    <div class="section-title-row">
      <h3 id="outbound-alerts-heading">Outbound push notifications (Connect)</h3>
      <Badge variant="primary" size="xs">{alertInstances.length} Configured</Badge>
    </div>

    <Button
      variant="secondary"
      size="sm"
      onclick={() => {
        showChannelPicker = true;
      }}
      ><Plus size={16} aria-hidden="true" />
      Add notification
    </Button>
  </header>

  <div class="connect-tile-grid" role="group" aria-label="Configured notification connections">
    {#each alertInstances as inst (inst.id)}
      {@const activeTriggers = extractAlertTriggers(inst.settings)}
      {@const health = statuses[inst.id]?.last_check}
      {@const feedback = testFeedback[inst.id]}

      {@const ChannelIcon = channelIconFor(inst.plugin)}
      <article class="bento-card connect-tile" class:disabled={!inst.enabled}>
        <button
          type="button"
          class="tile-hit"
          aria-label={`Configure ${inst.name}`}
          onclick={() => onOpenEdit(inst)}
        >
          <div class="tile-top">
            <span class="channel-icon-box" aria-hidden="true">
              <ChannelIcon size={18} aria-hidden="true" />
            </span>

            <div class="tile-identity">
              <div class="tile-name-row">
                <span
                  class="health-dot"
                  class:ok={inst.enabled && health?.healthy === true}
                  class:err={inst.enabled && health?.healthy === false}
                  aria-hidden="true"
                ></span>
                <strong>{inst.name}</strong>
              </div>
              <span class="channel-slug">{inst.plugin.toUpperCase()}</span>
            </div>

            <Badge variant={inst.enabled ? 'success' : 'grey'} size="xs" noDot={!inst.enabled}>
              {inst.enabled ? 'Active' : 'Paused'}
            </Badge>
          </div>

          <div class="trigger-pills">
            {#if activeTriggers.length > 0}
              {#each activeTriggers as trig (trig.key)}
                <span class="trigger-pill" title={trig.description}>{trig.shortLabel}</span>
              {/each}
            {:else}
              <span class="no-triggers-pill">
                <TriangleAlert size={16} aria-hidden="true" />
                <span>No events selected</span>
              </span>
            {/if}
          </div>
        </button>

        {#if feedback}
          <p class="test-feedback" class:ok={feedback.ok} class:err={!feedback.ok} role="status">
            {#if feedback.ok}<CircleCheck size={16} aria-hidden="true" />{:else}<CircleAlert
                size={16}
                aria-hidden="true"
              />{/if}
            <span>{feedback.message}</span>
          </p>
        {/if}

        <div class="tile-footer">
          <div class="tile-footer-left">
            <button
              type="button"
              class="mini-btn"
              title={inst.enabled ? 'Pause notifications' : 'Enable notifications'}
              aria-label={`${inst.enabled ? 'Pause' : 'Enable'} ${inst.name}`}
              onclick={() => onToggleEnabled(inst)}
            >
              {#if inst.enabled}<CirclePause size={16} aria-hidden="true" />{:else}<CirclePlay
                  size={16}
                  aria-hidden="true"
                />{/if}
            </button>
            <button
              type="button"
              class="mini-btn danger"
              title={`Delete ${inst.name}`}
              aria-label={`Delete ${inst.name}`}
              onclick={() => onRequestDelete(inst)}
            >
              <Trash2 size={16} aria-hidden="true" />
            </button>
          </div>

          <div class="tile-footer-right">
            <Button
              variant="ghost"
              size="sm"
              loading={Boolean(sendingTestIds[inst.id])}
              disabled={!inst.enabled || Boolean(sendingTestIds[inst.id])}
              onclick={() => void handleSendTest(inst)}
              ><Bell size={16} aria-hidden="true" />
              Test
            </Button>
            <Button variant="secondary" size="sm" onclick={() => onOpenEdit(inst)}
              ><SlidersHorizontal size={16} aria-hidden="true" />
              Configure
            </Button>
          </div>
        </div>
      </article>
    {/each}

    <!-- Authentic Sonarr/Radarr '+' Add Tile -->
    <button
      type="button"
      class="add-connect-tile"
      aria-label="Add notification connection"
      onclick={() => {
        showChannelPicker = true;
      }}
    >
      <span class="add-plus-circle" aria-hidden="true">
        <Plus size={16} aria-hidden="true" />
      </span>
      <strong>Add notification</strong>
      <span>Discord · Telegram · ntfy · Webhook</span>
    </button>
  </div>
</section>

<!-- Modal: Choose Notification Channel Type -->
<Modal
  open={showChannelPicker}
  onClose={() => {
    showChannelPicker = false;
  }}
  maxWidth="580px"
  accent="var(--cui-primary)"
  ariaLabel="Add notification connection"
>
  {#snippet header()}
    <div class="modal-title-wrap">
      <span class="modal-icon"><Megaphone size={18} aria-hidden="true" /></span>
      <div>
        <h3>Add notification connection</h3>
        <p class="modal-sub">
          Choose a push channel to notify on release grab, library import, quality upgrade, or
          health warning.
        </p>
      </div>
    </div>
    <button
      type="button"
      class="close-btn"
      aria-label="Close channel picker"
      onclick={() => {
        showChannelPicker = false;
      }}
    >
      <X size={18} aria-hidden="true" />
    </button>
  {/snippet}

  <div class="picker-grid" role="group" aria-label="Notification channel types">
    {#each ALERT_CHANNELS as ch (ch.slug)}
      {@const available = plugins.some((p) => p.plugin === ch.slug)}
      <button
        type="button"
        class="picker-tile"
        disabled={!available}
        onclick={() => pickChannel(ch.slug)}
      >
        <div class="picker-top">
          <span class="channel-icon-box" aria-hidden="true">
            <ch.icon size={16} aria-hidden="true" />
          </span>
          <strong>{ch.name}</strong>
        </div>
        <p>{ch.summary}</p>
      </button>
    {/each}
  </div>

  {#snippet footer()}
    <div class="picker-footer">
      <Button
        variant="ghost"
        size="sm"
        onclick={() => {
          showChannelPicker = false;
        }}
      >
        Cancel
      </Button>
    </div>
  {/snippet}
</Modal>

<style>
  .connect-cluster {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
  }

  .section-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--cui-space-sm);
    padding-bottom: var(--cui-space-xs);
    border-bottom: 1px solid var(--cui-line);
  }

  .section-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--cui-space-xs);
  }

  .section-title-row h3 {
    margin: 0;
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    font-weight: 700;
    color: var(--cui-text-primary);
  }

  .connect-tile-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 275px), 1fr));
    gap: var(--cui-space-sm);
  }

  .connect-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 24%, var(--cui-line));
    overflow: hidden;
  }

  .connect-tile.disabled {
    opacity: 0.72;
    border-color: var(--cui-line);
  }

  .tile-hit {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
    width: 100%;
    padding: 0.85rem 0.95rem 0.7rem;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .tile-hit:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: -2px;
  }

  .tile-top {
    display: flex;
    align-items: flex-start;
    gap: 0.55rem;
  }

  .channel-icon-box {
    width: 32px;
    height: 32px;
    border-radius: var(--cui-radius-sm);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-1);
    color: var(--cui-primary);
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .tile-identity {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tile-name-row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  .tile-name-row strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
    color: var(--cui-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .channel-slug {
    font: 700 var(--cui-text-xs)/1.2 var(--cui-font-mono);
    color: var(--cui-text-tertiary);
  }

  .health-dot {
    width: 7px;
    height: 7px;
    border-radius: var(--cui-radius-full);
    background: var(--cui-text-tertiary);
    flex-shrink: 0;
  }

  .health-dot.ok {
    background: var(--cui-secondary);
  }

  .health-dot.err {
    background: var(--cui-danger);
  }

  .trigger-pills {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }

  .trigger-pill {
    padding: 2px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 32%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-0));
    color: var(--cui-primary);
    font: 700 var(--cui-text-xs)/1.3 var(--cui-font-mono);
  }

  .no-triggers-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    padding: 2px 8px;
    border-radius: var(--cui-radius-full);
    border: 1px solid color-mix(in srgb, var(--cui-gold) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-gold) 11%, var(--cui-surface-0));
    color: var(--cui-gold);
    font: 700 var(--cui-text-xs)/1.3 var(--cui-font-mono);
  }

  .test-feedback {
    margin: 0 0.95rem 0.55rem;
    padding: 0.35rem 0.6rem;
    border-radius: var(--cui-radius-sm);
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-size: var(--cui-text-xs);
  }

  .test-feedback.ok {
    border: 1px solid color-mix(in srgb, var(--cui-secondary) 36%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-secondary) 9%, var(--cui-surface-1));
    color: var(--cui-secondary);
  }

  .test-feedback.err {
    border: 1px solid color-mix(in srgb, var(--cui-danger) 40%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-danger) 10%, var(--cui-surface-1));
    color: var(--cui-danger);
  }

  .tile-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    padding: 0.5rem 0.95rem;
    border-top: 1px solid var(--cui-line);
    background: color-mix(in srgb, var(--cui-surface-1) 75%, transparent);
  }

  .tile-footer-left,
  .tile-footer-right {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  .mini-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--cui-radius-sm);
    background: transparent;
    color: var(--cui-text-secondary);
    cursor: pointer;
    transition:
      color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .mini-btn:hover {
    color: var(--cui-primary);
    background: var(--cui-surface-2);
  }

  .mini-btn:focus-visible,
  .add-connect-tile:focus-visible,
  .picker-tile:focus-visible {
    outline: var(--cui-focus-ring);
    outline-offset: var(--cui-focus-offset);
  }

  .mini-btn.danger:hover {
    color: var(--cui-danger);
  }

  .add-connect-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    min-height: 140px;
    padding: 1rem;
    border: 1.5px dashed color-mix(in srgb, var(--cui-primary) 38%, var(--cui-line));
    border-radius: var(--cui-radius-md);
    background: color-mix(in srgb, var(--cui-primary) 4%, var(--cui-surface-1));
    color: var(--cui-text-primary);
    cursor: pointer;
    text-align: center;
    transition:
      border-color var(--cui-duration-fast) var(--cui-ease-out),
      background-color var(--cui-duration-fast) var(--cui-ease-out);
  }

  .add-connect-tile:hover {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-2));
  }

  .add-plus-circle {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 45%, var(--cui-line));
    background: color-mix(in srgb, var(--cui-primary) 12%, var(--cui-surface-0));
    color: var(--cui-primary);
  }

  .add-connect-tile strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
  }

  .add-connect-tile > span:last-child {
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }

  /* ── Picker Modal ── */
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

  .picker-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 220px), 1fr));
    gap: 0.65rem;
  }

  .picker-tile {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.85rem;
    border-radius: var(--cui-radius-surface);
    border: 1px solid var(--cui-line);
    background: var(--cui-surface-2);
    color: var(--cui-text-primary);
    text-align: left;
    cursor: pointer;
  }

  .picker-tile:hover:not(:disabled) {
    border-color: var(--cui-primary);
    background: color-mix(in srgb, var(--cui-primary) 7%, var(--cui-surface-2));
  }

  .picker-tile:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .picker-top {
    display: flex;
    align-items: center;
    gap: 0.55rem;
  }

  .picker-top strong {
    font-family: var(--cui-font-heading);
    font-size: var(--cui-text-sm);
  }

  .picker-tile p {
    margin: 0;
    font-size: var(--cui-text-xs);
    line-height: 1.45;
    color: var(--cui-text-secondary);
  }

  .picker-footer {
    display: flex;
    justify-content: flex-end;
    width: 100%;
  }

  @media (prefers-reduced-motion: reduce) {
    .mini-btn,
    .add-connect-tile {
      transition: none;
    }
  }
</style>
