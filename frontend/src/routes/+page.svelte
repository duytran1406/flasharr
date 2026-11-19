<script lang="ts">
  import { onMount } from 'svelte';
  import { home } from '$lib/stores/home.svelte';
  import TrendingCarousel from '$lib/components/dashboard/TrendingCarousel.svelte';
  import LibrarySummary from '$lib/components/dashboard/LibrarySummary.svelte';
  import AccountStatus from '$lib/components/dashboard/AccountStatus.svelte';
  import SystemHealth from '$lib/components/dashboard/SystemHealth.svelte';
  import RecentlyAdded from '$lib/components/dashboard/RecentlyAdded.svelte';
  import MiniCalendar from '$lib/components/dashboard/MiniCalendar.svelte';
  import NetflowStats from '$lib/components/dashboard/NetflowStats.svelte';
  import ActiveQueue from '$lib/components/dashboard/ActiveQueue.svelte';

  onMount(() => {
    const headerContainer = document.getElementById('header-dynamic-content');
    if (headerContainer) {
      headerContainer.innerHTML = `
        <div style="display: flex; align-items: center; gap: 0.75rem;">
          <span class="material-icons" style="color: var(--cui-primary); font-size: 1.5rem;">dashboard</span>
          <h1 style="font-size: 0.9rem; font-weight: 800; letter-spacing: 0.1em; text-transform: uppercase; margin: 0; color: #fff;">Dashboard</h1>
        </div>
      `;
    }

    home.loadAll();
  });
</script>

<svelte:head>
  <title>Dashboard - Flasharr</title>
</svelte:head>

<div class="dashboard-page">
  <!-- COLUMN A (70%) -->
  <div class="column-a">
    <!-- Row 1: Hero Banner with 3D Carousel -->
    <TrendingCarousel />

    <!-- Row 2: Status Cards -->
    <section class="status-section">
      <LibrarySummary />
      <AccountStatus />
      <SystemHealth />
    </section>

    <!-- Row 3: Recent Library -->
    <section class="library-section">
      <RecentlyAdded />
    </section>
  </div>

  <!-- COLUMN B (30%) -->
  <div class="column-b">
    <MiniCalendar />
    <NetflowStats />
    <ActiveQueue />
  </div>
</div>

<style>
  .dashboard-page {
    display: grid;
    grid-template-columns: 70% 30%;
    height: 100%;
    gap: 1rem;
    padding: 1rem;
    overflow: hidden;
    box-sizing: border-box;
  }

  .column-a {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
  }

  .status-section {
    flex: 0 0 15%;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 1rem;
    min-height: 0;
  }

  .library-section {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .column-b {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    box-sizing: border-box;
  }

  .column-b > :global(*) {
    flex: 1 1 0 !important;
    min-height: 0;
    overflow: hidden;
  }

  @media (max-width: 1024px) {
    .dashboard-page {
      grid-template-columns: 1fr;
      grid-template-rows: auto auto auto;
      overflow-y: auto;
    }

    .column-a {
      order: 1;
    }

    .column-b {
      order: 2;
      flex-direction: row;
      flex-wrap: wrap;
    }

    .status-section {
      flex: 0 0 auto;
    }

    .library-section {
      flex: 0 0 auto;
    }
  }

  @media (max-width: 768px) {
    .status-section {
      grid-template-columns: 1fr;
    }

    .column-b {
      flex-direction: column;
    }
  }
</style>
