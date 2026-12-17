<!--
  UserAvatar — round account avatar with status ring + dot.

  RECOVERY NOTE: no compiled evidence (tree-shaken out of every build). This is
  the pre-migration frontend version (frontend/src/lib/components/ui/UserAvatar.svelte
  at commit 8ae7c57^, 2026-04-17), which was moved into core-ui by that commit.
  Later core-ui edits to it, if any, are unknown.
-->
<script lang="ts">
  interface Props {
    src?: string;
    size?: number;
    status?: "VIP" | "Premium" | "GUEST" | "ACTIVE" | "INACTIVE";
    glow?: boolean;
  }

  let {
    src = "/images/flasharr_logo.png",
    size = 48,
    status = "GUEST",
    glow = true,
  }: Props = $props();

  const isVIP = $derived(status === "VIP");
  const isPremium = $derived(status === "Premium");
</script>

<div
  class="avatar-container"
  style="--size: {size}px;"
  class:vip={isVIP}
  class:premium={isPremium}
  class:guest={!isVIP && !isPremium}
  class:has-glow={glow}
>
  <div class="avatar-ring">
    <div class="avatar-inner">
      <div class="avatar-bg">
        <img {src} alt="Account Avatar" />
      </div>
    </div>
  </div>

  <!-- Status Indicator Dot -->
  <div class="status-dot" class:active={isVIP || isPremium} title={status}></div>
</div>

<style>
  .avatar-container {
    position: relative;
    width: var(--size);
    height: var(--size);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .avatar-ring {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: transform var(--cui-duration-base) var(--cui-ease-standard);
    padding: 2px; /* ring thickness */
  }

  /* VIP Status Ring */
  .vip .avatar-ring {
    background: linear-gradient(135deg, var(--cui-primary) 0%, var(--cui-secondary) 100%);
    box-shadow: var(--cui-glow-primary);
  }

  /* Premium Status Ring */
  .premium .avatar-ring {
    background: linear-gradient(
      135deg,
      var(--cui-gold) 0%,
      color-mix(in srgb, var(--cui-gold) 75%, var(--cui-text-primary)) 100%
    );
    box-shadow: 0 0 15px color-mix(in srgb, var(--cui-gold) 25%, transparent);
  }

  /* Guest Status Ring */
  .guest .avatar-ring {
    background: var(--cui-glass-border);
  }

  .avatar-inner {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    position: relative;
    background: var(--cui-surface-1);
    padding: 2px; /* gap between ring and image */
    overflow: hidden;
  }

  .avatar-bg {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--cui-surface-2);
  }

  .avatar-bg img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: 50%;
  }

  /* Glow Effect */
  .has-glow.vip .avatar-ring {
    animation: pulse-vip 2s infinite;
  }

  @keyframes pulse-vip {
    0%,
    100% {
      box-shadow: 0 0 20px color-mix(in srgb, var(--cui-primary) 30%, transparent);
    }
    50% {
      box-shadow: 0 0 30px color-mix(in srgb, var(--cui-primary) 50%, transparent);
    }
  }

  /* Status Dot */
  .status-dot {
    position: absolute;
    bottom: 2px;
    right: 2px;
    width: 22%;
    height: 22%;
    min-width: 10px;
    min-height: 10px;
    background: var(--cui-text-tertiary);
    border: 2px solid var(--cui-surface-1);
    border-radius: 50%;
    z-index: 2;
  }

  .status-dot.active {
    background: var(--cui-secondary);
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-secondary) 45%, transparent);
  }

  /* Hover Effect */
  .avatar-container:hover .avatar-ring {
    transform: scale(1.05);
  }
</style>
