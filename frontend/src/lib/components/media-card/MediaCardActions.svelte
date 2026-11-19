<script lang="ts">
  interface Props {
    href?: string | null;
    hide?: boolean;
  }
  let { href = null, hide = false }: Props = $props();
</script>

{#if !hide && href}
  <a href={href} class="details-link">
    <span>DETAILS</span>
    <span class="material-icons" aria-hidden="true">arrow_forward</span>
  </a>
{/if}

<style>
  .details-link {
    display: inline-flex;
    align-items: center;
    gap: var(--cui-space-xxs);
    padding: var(--cui-space-xxs) var(--cui-space-xs);
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, transparent);
    background: color-mix(in srgb, var(--cui-primary) 5%, transparent);
    color: var(--cui-primary);
    font-family: var(--cui-font-mono);
    font-size: 10px;
    font-weight: 900;
    letter-spacing: 0.15em;
    text-transform: uppercase;
    text-decoration: none;
    clip-path: polygon(
      4px 0,
      100% 0,
      100% calc(100% - 4px),
      calc(100% - 4px) 100%,
      0 100%,
      0 4px
    );
    transition: background var(--cui-duration-fast) var(--cui-ease-standard),
                border-color var(--cui-duration-fast) var(--cui-ease-standard),
                color var(--cui-duration-fast) var(--cui-ease-standard);
  }
  .details-link:hover {
    background: var(--cui-primary);
    border-color: var(--cui-primary);
    color: var(--cui-surface-0);
    box-shadow: var(--cui-glow-primary);
  }
  .details-link .material-icons {
    font-size: 14px;
  }
</style>
