<script lang="ts">
  import { Badge, Button } from '@media-set/core-ui';
  import { sendAlertTest } from '$lib/api/p0';
  import type { PluginDto } from '$lib/api/generated/PluginDto';
  import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
  import { toasts } from '$lib/stores/toasts';

  interface Props {
    plugins: PluginDto[];
    instances: PluginInstanceDto[];
    onOpenAdd: (slug: string) => void;
    onOpenEdit: (instance: PluginInstanceDto) => void;
    onToggleEnabled: (instance: PluginInstanceDto) => void;
    onRequestDelete: (instance: PluginInstanceDto) => void;
  }

  let { plugins, instances, onOpenAdd, onOpenEdit, onToggleEnabled, onRequestDelete }: Props =
    $props();

  const ALERT_CHANNELS = [
    {
      slug: 'discord',
      name: 'Discord Webhook',
      icon: 'forum',
      summary: 'Rich Cyber-Dark embeds with acquisition score breakdowns and poster thumbnails.',
    },
    {
      slug: 'telegram',
      name: 'Telegram Bot',
      icon: 'send',
      summary: 'Instant Telegram chat alerts on grab, library import, or provider degradation.',
    },
    {
      slug: 'ntfy',
      name: 'ntfy Push',
      icon: 'notifications_active',
      summary: 'Self-hosted or ntfy.sh mobile push notifications with priority tags.',
    },
    {
      slug: 'webhook',
      name: 'Generic JSON Webhook',
      icon: 'webhook',
      summary: 'Signed JSON event payloads for Home Assistant, Gotify, Apprise, or custom flows.',
    },
  ] as const;

  const ALERT_SLUGS = new Set<string>(ALERT_CHANNELS.map((c) => c.slug));
  const alertInstances = $derived(instances.filter((i) => ALERT_SLUGS.has(i.plugin)));

  let sendingTestIds = $state<Record<string, boolean>>({});

  async function handleSendTest(instance: PluginInstanceDto) {
    sendingTestIds = { ...sendingTestIds, [instance.id]: true };
    try {
      const res = await sendAlertTest(instance.id);
      if (res.ok) {
        toasts.success(`${instance.name}: ${res.message}`);
      } else {
        toasts.error(`${instance.name}: ${res.message}`);
      }
    } catch (err) {
      toasts.error(
        `${instance.name}: ${err instanceof Error ? err.message : 'Test notification failed.'}`,
      );
    } finally {
      sendingTestIds = { ...sendingTestIds, [instance.id]: false };
    }
  }
</script>

<section class="bento-card alerts-card" aria-labelledby="outbound-alerts-heading">
  <div class="bento-head cyan-accent alerts-head">
    <div class="head-title">
      <span class="material-icons" aria-hidden="true">campaign</span>
      <h3 id="outbound-alerts-heading">OUTBOUND PUSH NOTIFICATIONS</h3>
    </div>
    <Badge variant="primary" size="xs">{alertInstances.length} CONFIGURED</Badge>
  </div>

  <div class="alerts-body">
    <p class="alerts-intro">
      Receive instant push notifications when acquisitions start, finish importing into your media
      library, fail all fallback tiers, or when an integration degrades.
    </p>

    <div class="channel-catalog">
      {#each ALERT_CHANNELS as ch (ch.slug)}
        {@const available = plugins.some((p) => p.plugin === ch.slug)}
        <div class="catalog-tile">
          <div class="tile-top">
            <span class="material-icons tile-icon" aria-hidden="true">{ch.icon}</span>
            <strong>{ch.name}</strong>
          </div>
          <p>{ch.summary}</p>
          <Button
            variant="ghost"
            size="sm"
            icon="add"
            disabled={!available}
            onclick={() => onOpenAdd(ch.slug)}
          >
            Add {ch.name.split(' ')[0]}
          </Button>
        </div>
      {/each}
    </div>

    {#if alertInstances.length > 0}
      <div class="configured-list">
        {#each alertInstances as inst (inst.id)}
          <div class="instance-row">
            <div class="inst-info">
              <strong>{inst.name}</strong>
              <Badge variant={inst.enabled ? 'success' : 'default'} size="xs">
                {inst.plugin.toUpperCase()} · {inst.enabled ? 'ACTIVE' : 'DISABLED'}
              </Badge>
            </div>
            <div class="inst-actions">
              <Button
                variant="primary"
                size="sm"
                icon="notifications"
                loading={Boolean(sendingTestIds[inst.id])}
                disabled={!inst.enabled || Boolean(sendingTestIds[inst.id])}
                onclick={() => void handleSendTest(inst)}
              >
                Send Test Alert
              </Button>
              <Button variant="ghost" size="sm" icon="edit" onclick={() => onOpenEdit(inst)}>
                Edit
              </Button>
              <Button
                variant="ghost"
                size="sm"
                icon={inst.enabled ? 'pause' : 'play_arrow'}
                onclick={() => onToggleEnabled(inst)}
              >
                {inst.enabled ? 'Disable' : 'Enable'}
              </Button>
              <Button
                variant="danger"
                size="sm"
                icon="delete"
                onclick={() => onRequestDelete(inst)}
              >
                Delete
              </Button>
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</section>

<style>
  .alerts-card {
    margin-bottom: var(--cui-space-lg);
  }

  .alerts-head {
    justify-content: space-between;
  }

  .head-title {
    display: flex;
    align-items: center;
    gap: 0.55rem;
  }

  .alerts-body {
    position: relative;
    z-index: 1;
    padding: 1rem 1.15rem;
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }

  .alerts-intro {
    margin: 0;
    font-size: 0.8rem;
    line-height: 1.5;
    color: var(--cui-text-secondary);
  }

  .channel-catalog {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 0.75rem;
  }

  .catalog-tile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.55rem;
    padding: 0.85rem;
    border-radius: var(--cui-radius-surface, 10px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .tile-top {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--cui-text-primary);
    font-size: 0.84rem;
  }

  .tile-icon {
    color: var(--cui-primary);
    font-size: 1.1rem;
  }

  .catalog-tile p {
    margin: 0;
    font-size: 0.74rem;
    line-height: 1.45;
    color: var(--cui-text-secondary);
    flex: 1;
  }

  .configured-list {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--cui-glass-border);
  }

  .instance-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 0.65rem;
    padding: 0.65rem 0.85rem;
    border-radius: var(--cui-radius-control, 8px);
    background: var(--cui-surface-2);
    border: 1px solid var(--cui-glass-border);
  }

  .inst-info {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    flex-wrap: wrap;
  }

  .inst-info strong {
    font-size: 0.84rem;
    color: var(--cui-text-primary);
  }

  .inst-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
