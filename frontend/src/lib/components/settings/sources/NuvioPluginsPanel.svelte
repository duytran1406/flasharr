<script lang="ts">
  import WebStreamSourcesPanel from './WebStreamSourcesPanel.svelte';
  let { embeddedInBanner = false }: { embeddedInBanner?: boolean } = $props();
</script>

<WebStreamSourcesPanel plugin="nuvio" {embeddedInBanner} />
