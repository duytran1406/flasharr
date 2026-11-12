<script lang="ts">
  /**
   * The old setup address. The root layout shows the setup wizard whenever the
   * server says setup is needed, at any address, so this page only sends the
   * browser home.
   */
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';

  onMount(() => {
    void goto(resolve('/'), { replaceState: true });
  });
</script>
