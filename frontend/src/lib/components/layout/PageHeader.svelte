<!-- Lucian UX/UI Prompt #415 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#415 -->
<!--
  PageHeader — the single type-safe slot for the shell header.
  Uses Lucian #415 Breadcrumb for route navigation with unobstructed header width.
-->
<script lang="ts">
  import { Breadcrumb } from '@media-set/core-ui';
  import { buildHeaderBreadcrumbs } from './breadcrumbs';
  import { pageHeader } from '$lib/stores/pageHeader.svelte';

  let { pageContext, currentRoute = '/' }: { pageContext: string | null; currentRoute?: string } =
    $props();

  const crumbs = $derived(buildHeaderBreadcrumbs(currentRoute, $pageHeader));
</script>

{#if crumbs.length > 0}
  <div class="page-header">
    <div class="title-group">
      <Breadcrumb items={crumbs} currentAsHeading={!pageContext} />
    </div>
  </div>
{/if}

<style>
  .page-header {
    display: flex;
    align-items: center;
    flex: 1;
    min-width: 0;
  }

  .title-group {
    display: flex;
    align-items: center;
    min-width: 0;
    max-width: 100%;
  }
</style>
