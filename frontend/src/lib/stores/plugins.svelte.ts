/**
 * Plugin types, configured instances and their health (task M1-12).
 *
 * Instance changes arrive as `settings` events (section `plugin_instances`) and
 * health changes as `provider` events; the browser never triggers checks on a
 * timer (ACCEPTANCE B-RT-10).
 */

import { del, get, post, put } from '$lib/api/client';
import type { CreatePluginInstance } from '$lib/api/generated/CreatePluginInstance';
import type { EventItem } from '$lib/api/generated/EventItem';
import type { HealthCheckDto } from '$lib/api/generated/HealthCheckDto';
import type { PluginDto } from '$lib/api/generated/PluginDto';
import type { PluginInstanceDto } from '$lib/api/generated/PluginInstanceDto';
import type { ProviderStatusDto } from '$lib/api/generated/ProviderStatusDto';
import type { TestPluginSettings } from '$lib/api/generated/TestPluginSettings';
import type { UpdatePluginInstance } from '$lib/api/generated/UpdatePluginInstance';
import { realtime, type TopicHandlers } from '$lib/api/socket';

/** The part of the realtime socket the stores use; tests pass a fake. */
export interface Subscriber {
  subscribe(topic: string, handlers: TopicHandlers): () => void;
}

const INSTANCES_SECTION = 'plugin_instances';

function instancePath(id: string): string {
  return `/api/plugin-instances/${encodeURIComponent(id)}`;
}

export class PluginsStore {
  plugins = $state<PluginDto[]>([]);
  instances = $state<PluginInstanceDto[]>([]);
  /** Last health check per instance id. */
  statuses = $state<Record<string, ProviderStatusDto>>({});
  loaded = $state(false);
  private stops: Array<() => void> = [];

  start(socket: Subscriber = realtime(), now: () => number = Date.now): void {
    if (this.stops.length > 0) return;
    const reload = () => {
      if (this.loaded) void this.load().catch(() => {});
    };
    this.stops.push(
      socket.subscribe('settings', {
        onEvents: (items) => {
          const touched = items.some(
            (item) =>
              item.event.kind === 'settings_changed' && item.event.section === INSTANCES_SECTION,
          );
          if (touched) reload();
        },
        onResync: reload,
      }),
      socket.subscribe('provider', {
        onEvents: (items) => this.applyProviderEvents(items, now()),
        onResync: reload,
      }),
    );
  }

  stop(): void {
    for (const stop of this.stops) stop();
    this.stops = [];
    this.loaded = false;
    this.plugins = [];
    this.instances = [];
    this.statuses = {};
  }

  async load(): Promise<void> {
    const [plugins, instances, statuses] = await Promise.all([
      get<PluginDto[]>('/api/plugins'),
      get<PluginInstanceDto[]>('/api/plugin-instances'),
      get<ProviderStatusDto[]>('/api/providers/status'),
    ]);
    this.plugins = plugins;
    this.instances = instances;
    this.statuses = Object.fromEntries(statuses.map((status) => [status.instance_id, status]));
    this.loaded = true;
  }

  pluginOf(name: string): PluginDto | undefined {
    return this.plugins.find((plugin) => plugin.plugin === name);
  }

  async create(input: CreatePluginInstance): Promise<PluginInstanceDto> {
    const created = await post<PluginInstanceDto>('/api/plugin-instances', input);
    this.instances = [...this.instances.filter((item) => item.id !== created.id), created];
    return created;
  }

  async update(id: string, input: UpdatePluginInstance): Promise<PluginInstanceDto> {
    const updated = await put<PluginInstanceDto>(instancePath(id), input);
    this.instances = this.instances.map((item) => (item.id === id ? updated : item));
    return updated;
  }

  async remove(id: string): Promise<void> {
    await del(instancePath(id));
    this.instances = this.instances.filter((item) => item.id !== id);
    this.statuses = Object.fromEntries(
      Object.entries(this.statuses).filter(([instanceId]) => instanceId !== id),
    );
  }

  /** Runs a check of a saved instance now and records the result. */
  async test(id: string, now: () => number = Date.now): Promise<HealthCheckDto> {
    const result = await post<HealthCheckDto>(`${instancePath(id)}/test`);
    const current = this.statuses[id];
    if (current) {
      this.statuses = {
        ...this.statuses,
        [id]: { ...current, last_check: result, checked_at: now() },
      };
    }
    return result;
  }

  /** Checks settings that are not saved yet. */
  testUnsaved(plugin: string, input: TestPluginSettings): Promise<HealthCheckDto> {
    return post<HealthCheckDto>(`/api/plugins/${encodeURIComponent(plugin)}/test`, input);
  }

  private applyProviderEvents(items: EventItem[], at: number): void {
    let statuses = this.statuses;
    for (const { event } of items) {
      if (event.kind !== 'provider_status_changed') continue;
      const current = statuses[event.instance];
      if (!current) continue;
      const check: HealthCheckDto = {
        healthy: event.healthy,
        message: event.message,
        latency_ms: null,
      };
      statuses = {
        ...statuses,
        [event.instance]: { ...current, last_check: check, checked_at: at },
      };
    }
    this.statuses = statuses;
  }
}

export const pluginsStore = new PluginsStore();
