<!-- Lucian UX/UI Prompt #363 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#363 -->
<script lang="ts">
  import { onMount } from 'svelte';

  const WAVE_LIFETIME_MS = 1900;
  const WAVE_SPEED = 170;
  const WAVE_BAND = 90;
  const WAVE_FREQ = 14;
  const WAVE_ENV = 60;
  const WAVE_DECAY = 1.75;
  const MAX_WAVES = 8;
  const MOVE_THROTTLE_MS = 150;
  const MOVE_AMP = 0.24;
  const PRESS_AMP = 0.75;
  const CLAMP_MIN = -0.65;
  const CLAMP_MAX = 0.95;
  const CALM_THRESHOLD = 0.04;
  const DISPLACE_Y = 1.6;
  const HUE_BASE = 194;
  const HUE_SHIFT = 16;

  const GAP = 22;
  const BASE_RADIUS = 1.2;
  const SWELL_RADIUS = 1.45;
  const CALM_ALPHA = 0.16;
  const ACTIVE_ALPHA = 0.48;
  const TAU = Math.PI * 2;

  interface Wave {
    x: number;
    y: number;
    t: number;
    a: number;
  }

  interface ActiveWave {
    x: number;
    y: number;
    front: number;
    innerR: number;
    frontSq: number;
    innerRSq: number;
    ampDecay: number;
  }

  let root: HTMLDivElement | undefined;
  let canvas: HTMLCanvasElement | undefined;

  onMount(() => {
    const el = root;
    const cv = canvas;
    if (!el || !cv) return;

    const ctx = cv.getContext('2d');
    if (!ctx) return;

    const cleanups: Array<() => void> = [];
    const motionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
    let reducedMotion = motionQuery.matches;
    let width = 0;
    let height = 0;
    let dots = new Float32Array(0);
    let idleColor = '#8798ae';
    let waves: Wave[] = [];
    let lastAdd = 0;
    let visible = true;
    let raf = 0;

    function readIdleColor(): void {
      idleColor = getComputedStyle(el!).getPropertyValue('--ux-ink-3').trim() || '#8798ae';
    }

    function buildGrid(): void {
      width = window.innerWidth;
      height = window.innerHeight;
      const dpr = Math.min(2, window.devicePixelRatio || 1);

      cv!.width = Math.max(1, Math.round(width * dpr));
      cv!.height = Math.max(1, Math.round(height * dpr));
      ctx!.setTransform(dpr, 0, 0, dpr, 0, 0);

      const cols = Math.max(1, Math.floor(width / GAP));
      const rows = Math.max(1, Math.floor(height / GAP));
      const offsetX = (width - (cols - 1) * GAP) * 0.5;
      const offsetY = (height - (rows - 1) * GAP) * 0.5;

      const coords = new Float32Array(cols * rows * 2);
      let idx = 0;
      for (let row = 0; row < rows; row++) {
        const y = offsetY + row * GAP;
        for (let col = 0; col < cols; col++) {
          coords[idx++] = offsetX + col * GAP;
          coords[idx++] = y;
        }
      }
      dots = coords;
      readIdleColor();
    }

    function drawCalm(): void {
      ctx!.clearRect(0, 0, width, height);
      if (dots.length === 0) return;

      ctx!.globalAlpha = CALM_ALPHA;
      ctx!.fillStyle = idleColor;
      ctx!.beginPath();
      for (let i = 0; i < dots.length; i += 2) {
        const x = dots[i];
        const y = dots[i + 1];
        ctx!.moveTo(x + BASE_RADIUS, y);
        ctx!.arc(x, y, BASE_RADIUS, 0, TAU);
      }
      ctx!.fill();
      ctx!.globalAlpha = 1;
    }

    function draw(now: number): boolean {
      const alive: Wave[] = [];
      const active: ActiveWave[] = [];
      let minX = Infinity;
      let maxX = -Infinity;
      let minY = Infinity;
      let maxY = -Infinity;

      for (let i = 0; i < waves.length; i++) {
        const w = waves[i];
        const ageMs = now - w.t;
        if (ageMs >= WAVE_LIFETIME_MS) continue;
        alive.push(w);

        const age = ageMs / 1000;
        const front = age * WAVE_SPEED;
        const innerR = Math.max(0, front - WAVE_BAND);
        active.push({
          x: w.x,
          y: w.y,
          front,
          innerR,
          frontSq: front * front,
          innerRSq: innerR * innerR,
          ampDecay: w.a * Math.exp(-age * WAVE_DECAY),
        });

        if (w.x - front < minX) minX = w.x - front;
        if (w.x + front > maxX) maxX = w.x + front;
        if (w.y - front < minY) minY = w.y - front;
        if (w.y + front > maxY) maxY = w.y + front;
      }

      waves = alive;

      if (active.length === 0) {
        drawCalm();
        return false;
      }

      ctx!.clearRect(0, 0, width, height);

      const activeDots: number[] = [];
      ctx!.globalAlpha = CALM_ALPHA;
      ctx!.fillStyle = idleColor;
      ctx!.beginPath();

      for (let i = 0; i < dots.length; i += 2) {
        const dx = dots[i];
        const dy = dots[i + 1];
        let h = 0;

        if (dx >= minX && dx <= maxX && dy >= minY && dy <= maxY) {
          for (let j = 0; j < active.length; j++) {
            const w = active[j];
            const ox = dx - w.x;
            const oy = dy - w.y;
            const distSq = ox * ox + oy * oy;
            if (distSq > w.frontSq || distSq < w.innerRSq) continue;

            const k = Math.sqrt(distSq) - w.front;
            if (k > 0 || k < -WAVE_BAND) continue;
            h += Math.sin(k / WAVE_FREQ) * Math.exp(k / WAVE_ENV) * w.ampDecay;
          }
        }

        const m = Math.max(CLAMP_MIN, Math.min(CLAMP_MAX, h));
        if (Math.abs(m) < CALM_THRESHOLD) {
          ctx!.moveTo(dx + BASE_RADIUS, dy);
          ctx!.arc(dx, dy, BASE_RADIUS, 0, TAU);
        } else {
          activeDots.push(dx, dy, m);
        }
      }

      ctx!.fill();

      if (activeDots.length > 0) {
        for (let i = 0; i < activeDots.length; i += 3) {
          const dx = activeDots[i];
          const dy = activeDots[i + 1];
          const m = activeDots[i + 2];
          const positive = m > 0 ? m : 0;
          const negative = m < 0 ? m : 0;
          const r = BASE_RADIUS + positive * SWELL_RADIUS;
          const hue = HUE_BASE - positive * HUE_SHIFT;
          const light = 54 + positive * 14 - negative * 8;
          const intensity = Math.min(1, Math.abs(m) / 0.85);

          ctx!.globalAlpha = CALM_ALPHA + intensity * (ACTIVE_ALPHA - CALM_ALPHA);
          ctx!.fillStyle = `hsl(${hue.toFixed(0)} 92% ${light.toFixed(0)}%)`;
          ctx!.beginPath();
          ctx!.arc(dx, dy - m * DISPLACE_Y, r, 0, TAU);
          ctx!.fill();
        }
      }

      ctx!.globalAlpha = 1;
      return true;
    }

    function stopLoop(): void {
      if (raf) {
        cancelAnimationFrame(raf);
        raf = 0;
      }
    }

    function frame(now: number): void {
      raf = 0;
      if (!el!.isConnected || !visible || document.hidden || reducedMotion) return;
      if (draw(now)) {
        raf = requestAnimationFrame(frame);
      }
    }

    function schedule(): void {
      if (reducedMotion) {
        stopLoop();
        waves = [];
        drawCalm();
        return;
      }
      if (!raf && visible && !document.hidden && waves.length > 0) {
        raf = requestAnimationFrame(frame);
      }
    }

    function addWave(x: number, y: number, a: number): void {
      if (reducedMotion) return;
      waves.push({ x, y, t: performance.now(), a });
      if (waves.length > MAX_WAVES) waves.shift();
      schedule();
    }

    function onPointerMove(e: PointerEvent): void {
      if (reducedMotion || !visible || document.hidden) return;
      const now = performance.now();
      if (now - lastAdd < MOVE_THROTTLE_MS) return;
      lastAdd = now;
      addWave(e.clientX, e.clientY, MOVE_AMP);
    }

    function onPointerDown(e: PointerEvent): void {
      if (reducedMotion || !visible || document.hidden) return;
      addWave(e.clientX, e.clientY, PRESS_AMP);
    }

    function onResize(): void {
      buildGrid();
      if (reducedMotion || waves.length === 0) {
        drawCalm();
      } else {
        draw(performance.now());
      }
    }

    function onVisibilityChange(): void {
      if (document.hidden) {
        stopLoop();
      } else if (waves.length > 0) {
        schedule();
      } else {
        drawCalm();
      }
    }

    function onMotionChange(e: MediaQueryListEvent): void {
      reducedMotion = e.matches;
      if (reducedMotion) {
        stopLoop();
        waves = [];
        drawCalm();
      }
    }

    buildGrid();
    drawCalm();

    window.addEventListener('pointermove', onPointerMove, { passive: true });
    cleanups.push(() => window.removeEventListener('pointermove', onPointerMove));

    window.addEventListener('pointerdown', onPointerDown, { passive: true });
    cleanups.push(() => window.removeEventListener('pointerdown', onPointerDown));

    window.addEventListener('resize', onResize, { passive: true });
    cleanups.push(() => window.removeEventListener('resize', onResize));

    document.addEventListener('visibilitychange', onVisibilityChange);
    cleanups.push(() => document.removeEventListener('visibilitychange', onVisibilityChange));

    motionQuery.addEventListener('change', onMotionChange);
    cleanups.push(() => motionQuery.removeEventListener('change', onMotionChange));

    if ('IntersectionObserver' in window) {
      const observer = new IntersectionObserver((entries) => {
        visible = entries[0]?.isIntersecting ?? true;
        if (!visible) {
          stopLoop();
        } else if (waves.length > 0) {
          schedule();
        }
      });
      observer.observe(el);
      cleanups.push(() => observer.disconnect());
    }

    return () => {
      stopLoop();
      for (const cleanup of cleanups) cleanup();
    };
  });
</script>

<div bind:this={root} class="ux u363" aria-hidden="true">
  <canvas bind:this={canvas} class="u363-cv"></canvas>
</div>

<style>
  .u363 {
    position: fixed;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
    background:
      radial-gradient(
        68% 54% at 14% 8%,
        color-mix(in srgb, var(--cui-primary) 14%, transparent) 0%,
        color-mix(in srgb, var(--cui-info) 6%, transparent) 38%,
        transparent 70%
      ),
      radial-gradient(
        58% 48% at 86% 24%,
        color-mix(in srgb, var(--cui-aurora) 13%, transparent) 0%,
        color-mix(in srgb, var(--cui-primary) 4%, transparent) 44%,
        transparent 72%
      ),
      radial-gradient(
        54% 46% at 72% 94%,
        color-mix(in srgb, var(--cui-secondary) 9%, transparent) 0%,
        transparent 66%
      ),
      linear-gradient(
        135deg,
        color-mix(in srgb, var(--cui-primary) 9%, var(--cui-surface-1)) 0%,
        color-mix(in srgb, var(--cui-info) 5%, var(--cui-surface-2)) 34%,
        var(--cui-surface-1) 66%,
        color-mix(in srgb, var(--cui-aurora) 10%, var(--cui-surface-0)) 100%
      );
  }

  .u363-cv {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }
</style>
