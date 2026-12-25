<!-- Lucian UX/UI Prompt #385 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#385 -->
<!-- Lucian UX/UI Prompt #330 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#330 -->
<!-- Lucian UX/UI Prompt #080 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#080 -->
<script lang="ts">
  import { onMount } from 'svelte';
  import type { SourceRow } from '$lib/stores/search.reducer';
  import { searchProgressGroups } from './searchProgress';
  import { globePoints } from './globeGeometry';

  interface Props {
    sources?: SourceRow[];
    resultCount?: number;
    done?: boolean;
    onCancel?: () => void;
  }
  let { sources = [], resultCount = 0, done = false, onCancel }: Props = $props();
  const progress = $derived(searchProgressGroups(sources));
  const title = $derived(
    done
      ? 'Search complete'
      : progress.active
        ? `(${progress.active.index}/${progress.total}) ${progress.active.label}`
        : progress.total
          ? 'Finishing search'
          : 'Connecting to sources',
  );
  const failedSuffix = $derived(progress.failed ? ` · ${progress.failed} unavailable` : '');
  const subtitle = $derived.by(() => {
    if (resultCount > 0) {
      return `${resultCount.toLocaleString()} ${resultCount === 1 ? 'result' : 'results'} found${failedSuffix}`;
    }
    if (done) return `No results found${failedSuffix}`;
    if (progress.total > 0) return `0 results found${failedSuffix}`;
    return 'Waiting for sources to connect';
  });
  const frames = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
  let root: HTMLElement;
  let canvas: HTMLCanvasElement;
  let painted = $state(false);
  let stopArtwork = () => {};
  $effect(() => {
    if (done) stopArtwork();
  });

  onMount(() => {
    const maybeContext = canvas.getContext('2d');
    if (!maybeContext) return;
    const context: CanvasRenderingContext2D = maybeContext;
    const preference = window.matchMedia('(prefers-reduced-motion: reduce)');
    const theme = getComputedStyle(root);
    const color = theme.getPropertyValue('--cui-primary').trim();
    const surface = theme.getPropertyValue('--cui-surface-1').trim();
    const points = globePoints();
    const tiltSin = Math.sin(-0.32),
      tiltCos = Math.cos(-0.32);
    const orbits = [
      { major: 166, minor: 49, tilt: -0.32, phase: 2.7, speed: 0.88 },
      { major: 131, minor: 73, tilt: 1.04, phase: 0.24, speed: 1.12 },
    ];
    const stars = Array.from({ length: 280 }, () => ({ x: 0, y: 0, z: 1 }));
    function spawn(star: (typeof stars)[number], far = false) {
      star.x = (Math.random() - 0.5) * 2;
      star.y = (Math.random() - 0.5) * 2;
      star.z = far ? 1 : 0.05 + Math.random() * 0.95;
    }
    stars.forEach((star) => spawn(star));
    let width = 340,
      height = 420,
      frame = 0,
      last = 0,
      elapsed = 0,
      visible = true;
    const slotElement = root.querySelector<HTMLElement>('.globe-slot');
    let slotSize = 280,
      slotTop = 24;

    function drawOrbits(front: boolean) {
      for (const { major, minor, tilt, phase, speed } of orbits) {
        context.save();
        context.rotate(tilt);
        context.globalAlpha = front ? 0.42 : 0.2;
        context.beginPath();
        context.ellipse(0, 0, major, minor, 0, front ? 0 : Math.PI, front ? Math.PI : Math.PI * 2);
        context.stroke();
        const angle = phase + elapsed * speed;
        if (Math.sin(angle) >= 0 === front) {
          context.translate(major * Math.cos(angle), minor * Math.sin(angle));
          context.beginPath();
          context.arc(0, 0, 6, 0, Math.PI * 2);
          context.globalAlpha = 0.16;
          context.fill();
          context.beginPath();
          context.arc(0, 0, 2.6, 0, Math.PI * 2);
          context.globalAlpha = front ? 1 : 0.65;
          context.fill();
        }
        context.restore();
      }
    }

    function draw(dt = 0) {
      context.clearRect(0, 0, width, height);
      const focal = (Math.min(width, height) * 150) / 340;
      context.strokeStyle = color;
      for (const star of stars) {
        const previous = star.z;
        star.z -= 0.22 * dt;
        if (star.z <= 0.02) {
          spawn(star, true);
          continue;
        }
        const x = width / 2 + (star.x / star.z) * focal;
        const y = height / 2 + (star.y / star.z) * focal;
        if (x < -20 || x > width + 20 || y < -20 || y > height + 20) {
          spawn(star, true);
          continue;
        }
        context.globalAlpha = Math.min(1, (1 - star.z) * 1.4) * 0.22;
        context.lineWidth = Math.max(0.6, (1 - star.z) * 2.6);
        context.beginPath();
        context.moveTo(
          width / 2 + (star.x / (previous + 0.22 * 0.03)) * focal,
          height / 2 + (star.y / (previous + 0.22 * 0.03)) * focal,
        );
        context.lineTo(x + 0.01, y);
        context.stroke();
      }
      const scale = Math.min(slotSize / 280, (width - 12) / 336);
      if (scale <= 0) return;
      context.save();
      context.translate(width / 2, slotTop + slotSize / 2);
      context.scale(scale, scale);
      context.fillStyle = color;
      context.lineWidth = 1;
      drawOrbits(false);

      // The opaque sphere hides the far arcs and satellites, not the near ones.
      const radius = 99;
      context.beginPath();
      context.arc(0, 0, radius, 0, Math.PI * 2);
      context.globalAlpha = 1;
      context.fillStyle = surface;
      context.fill();
      context.globalAlpha = 0.28;
      context.stroke();
      const glow = context.createRadialGradient(-30, -38, 0, 0, 0, radius + 23);
      glow.addColorStop(0, color);
      glow.addColorStop(1, 'transparent');
      context.fillStyle = glow;
      context.globalAlpha = 0.15;
      context.fillRect(-122, -122, 244, 244);

      const rotation = -2.1 + elapsed * 0.18;
      const sin = Math.sin(rotation),
        cos = Math.cos(rotation);
      context.fillStyle = color;
      for (const [x, y, z] of points) {
        const rotatedZ = z * cos - x * sin;
        const depth = (y * tiltSin + rotatedZ * tiltCos + 0.15) / 1.15;
        if (depth <= 0) continue;
        const size = 0.55 + depth;
        context.globalAlpha = 0.12 + depth * 0.78;
        context.fillRect(
          (x * cos + z * sin) * radius - size / 2,
          (rotatedZ * tiltSin - y * tiltCos) * radius - size / 2,
          size,
          size,
        );
      }
      drawOrbits(true);
      context.restore();
    }
    function stop() {
      cancelAnimationFrame(frame);
      frame = 0;
      last = 0;
    }
    function animate(now: number) {
      frame = 0;
      if (done || preference.matches || document.hidden || !visible) return;
      const dt = last ? Math.min(0.05, Math.max(0, (now - last) / 1000)) : 0;
      last = now;
      elapsed += dt;
      draw(dt);
      frame = requestAnimationFrame(animate);
    }
    function sync() {
      stop();
      draw();
      if (!done && !preference.matches && !document.hidden && visible)
        frame = requestAnimationFrame(animate);
    }
    function resize() {
      width = Math.max(1, root.clientWidth);
      height = Math.max(1, root.clientHeight);
      slotSize = slotElement?.clientWidth ?? 280;
      slotTop = slotElement?.offsetTop ?? 24;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      canvas.width = Math.round(width * dpr);
      canvas.height = Math.round(height * dpr);
      context.setTransform(dpr, 0, 0, dpr, 0, 0);
      sync();
    }
    const resizeObserver = new ResizeObserver(resize);
    const observer = new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting;
      sync();
    });
    resizeObserver.observe(root);
    observer.observe(root);
    preference.addEventListener('change', sync);
    document.addEventListener('visibilitychange', sync);
    stopArtwork = stop;
    resize();
    painted = true;
    return () => {
      stop();
      resizeObserver.disconnect();
      observer.disconnect();
      preference.removeEventListener('change', sync);
      document.removeEventListener('visibilitychange', sync);
      stopArtwork = () => {};
    };
  });
</script>

<section class="search-observatory" class:is-done={done} bind:this={root}>
  <canvas bind:this={canvas} aria-hidden="true" data-testid="orbit-canvas"></canvas>
  <div class="globe-slot" aria-hidden="true">
    {#if !painted}<div class="static-orbit" data-testid="static-orbit"></div>{/if}
  </div>
  <div class="search-status" role="status" aria-live="polite">
    <h3>
      {#if !done}<span class="braille" aria-hidden="true"
          ><span class="frames">
            {#each [...frames, frames[0]] as glyph, i (i)}<span>{glyph}</span>{/each}
          </span></span
        >{/if}{title}
    </h3>
    <p>{subtitle}</p>
  </div>
  {#if !done && onCancel}<button
      class="cui-button cancel"
      data-variant="ghost"
      data-search-cancel
      type="button"
      onclick={onCancel}>Cancel search</button
    >{/if}
</section>

<style>
  .search-observatory {
    position: relative;
    isolation: isolate;
    min-height: 420px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 24px 16px;
    overflow: hidden;
    color: var(--cui-text-primary);
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: -1;
  }
  .globe-slot {
    width: 280px;
    max-width: 100%;
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    flex: none;
  }
  .static-orbit {
    width: 70%;
    aspect-ratio: 1;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 30%, transparent);
    border-radius: 50%;
    background: radial-gradient(
        circle,
        color-mix(in srgb, var(--cui-primary) 40%, transparent) 1px,
        transparent 1.5px
      )
      center / 9px 9px;
    position: relative;
    color: color-mix(in srgb, var(--cui-primary) 40%, transparent);
  }
  .static-orbit::before,
  .static-orbit::after {
    content: '';
    position: absolute;
    inset: 25% -20%;
    border: 1px solid;
    border-radius: 50%;
    transform: rotate(-18deg);
  }
  .static-orbit::after {
    inset: 15% -12%;
    transform: rotate(60deg);
  }
  .search-status {
    text-align: center;
    max-width: 100%;
  }
  h3 {
    margin: 16px 0 8px;
    font-size: 1.125rem;
    line-height: 1.5;
    font-weight: 600;
    overflow-wrap: anywhere;
    color: var(--cui-primary);
  }
  p {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: 0.8125rem;
    line-height: 1.5;
    font-variant-numeric: tabular-nums;
  }
  .cancel {
    margin-top: 20px;
    min-height: 44px;
  }
  .braille {
    display: inline-block;
    height: 1.5em;
    width: 1em;
    overflow: hidden;
    vertical-align: bottom;
    color: inherit;
    margin-right: 6px;
  }
  .frames {
    display: flex;
    flex-direction: column;
    animation: braille 0.8s steps(10, end) infinite;
  }
  .frames > span {
    height: 1.5em;
    flex: none;
  }
  @keyframes braille {
    to {
      transform: translateY(-15em);
    }
  }
  @media (max-width: 640px) {
    .search-observatory {
      min-height: 360px;
      padding: 24px 0;
    }
    .globe-slot {
      width: 240px;
    }
    h3 {
      font-size: 1rem;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .frames {
      animation: none;
    }
  }
</style>
