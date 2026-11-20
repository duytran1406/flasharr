<script lang="ts">
  import { systemStore, type ActivityEvent, type LogEntry } from '$lib/stores/system';
  import { toasts } from '$lib/stores/toasts';
  import SettingsLogPanel from '$lib/components/settings/SettingsLogPanel.svelte';

  interface Props {
    logs: LogEntry[];
    activities: ActivityEvent[];
    activeCategory: 'services' | 'system';
  }
  let { logs, activities, activeCategory = $bindable() }: Props = $props();

  function clearLogs() {
    systemStore.clearLogs();
    toasts.success('Log view cleared until new entries arrive');
  }
</script>

<SettingsLogPanel
  {logs}
  {activities}
  onClearLogs={clearLogs}
  bind:activeCategory
/>

<style>
  :global(.logs-panel-inner .log-panel) {
    height: 100%;
    width: 100%;
  }
</style>
