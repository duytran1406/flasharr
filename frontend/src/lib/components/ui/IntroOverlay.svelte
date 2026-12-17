<script lang="ts">
  import { onMount } from 'svelte';
  import { animate, createTimeline, set as animeSet } from '$lib/animations';
  import { ui } from '$lib/stores/ui.svelte';

  interface Props {
    checkConfig?: () => Promise<string>;
    onComplete?: (destination: string) => void;
  }
  let { checkConfig, onComplete }: Props = $props();

  let pendingDestination: string | null = null;

  /* ── DOM refs ── */
  let overlay: HTMLDivElement;
  let flashLayer: HTMLDivElement;
  let logoImg: HTMLImageElement;
  let chromaR: HTMLImageElement; // orange-red clone
  let chromaB: HTMLImageElement; // purple-blue clone
  let glowOrb: HTMLDivElement;
  let streakLine: HTMLDivElement;
  let titleWrap: HTMLDivElement;
  let titleEl: HTMLDivElement;
  let ringInner: HTMLDivElement;
  let ringOuter: HTMLDivElement;
  let scanLine: HTMLDivElement;
  let particleBox: HTMLDivElement;

  let idleAnims: Array<{ pause: () => void }> = [];
  let idleRunning = false;

  const TITLE = 'FLASHARR';
  const SUBTITLE = 'Fshare × Arr Media Suite';
  const GLITCH_CHARS = '!<>-_\\/[]{}-=+*^?#_01';

  let activeIntervals: Array<ReturnType<typeof setInterval>> = [];

  function primaryGlow(alpha: number): string {
    return `color-mix(in srgb, var(--cui-primary) ${Math.round(alpha * 100)}%, transparent)`;
  }

  /* ── Scramble text decode ── */
  function scrambleDecode(el: HTMLElement, text: string, speed = 30) {
    let frame = 0;
    const id = setInterval(() => {
      el.textContent = text
        .split('')
        .map((ch, i) =>
          i < frame ? ch : GLITCH_CHARS[Math.floor(Math.random() * GLITCH_CHARS.length)],
        )
        .join('');
      if (frame >= text.length) {
        clearInterval(id);
        activeIntervals = activeIntervals.filter((i) => i !== id);
      }
      frame += 1;
    }, speed);
    activeIntervals.push(id);
  }

  /* ═══════════════════════════════════════════════
     PHASE 1 — APPEAR  (Cinema-grade logo reveal)
     Total: ~2.4s
  ═══════════════════════════════════════════════ */
  function playAppear() {
    const tl = createTimeline({ autoplay: true, onComplete: playIdle });

    /* ─── Act 1: Darkness & anticipation (0–800ms) ─── */

    // A thin horizontal light streak races across the screen left→right
    tl.add(
      streakLine,
      {
        translateX: ['-110vw', '110vw'],
        opacity: [0, 1, 1, 0],
        scaleY: [0.5, 1, 1, 0.5],
        duration: 700,
        ease: 'inOutQuart',
      },
      100,
    );

    // As streak passes center, a soft glow orb blooms behind where logo will be
    tl.add(
      glowOrb,
      {
        scale: [0, 1.3],
        opacity: [0, 0.8],
        duration: 400,
        ease: 'outQuad',
      },
      300,
    );

    /* ─── Impact fires right as streak crosses center ─── */

    // Hard white flash — very brief
    tl.add(
      flashLayer,
      {
        opacity: [0, 0.9, 0],
        duration: 180,
        ease: 'outQuad',
      },
      500,
    );

    // Inner ring expands
    tl.add(
      ringInner,
      {
        scale: [0, 1],
        opacity: [0.8, 0],
        duration: 600,
        ease: 'outCubic',
      },
      520,
    );

    // Outer ring expands (staggered)
    tl.add(
      ringOuter,
      {
        scale: [0, 1],
        opacity: [0.5, 0],
        duration: 800,
        ease: 'outCubic',
      },
      550,
    );

    // VIBRANT GLITCH ENTRY (Sync with Logo Slam)
    tl.add(
      [chromaR, chromaB],
      {
        opacity: [0, 1, 0.4, 0.8, 0],
        translateX: () => (Math.random() > 0.5 ? 1 : -1) * (Math.random() * 15 + 5),
        duration: 450,
        ease: 'linear',
      },
      500,
    );

    // Violent Logo Slam / White Glitch Entry (logo appears here, no fade-in)
    tl.add(
      logoImg,
      {
        opacity: [0, 1],
        scale: [1.6, 1],
        filter: [
          'brightness(30) blur(20px)',
          'brightness(8) blur(10px)',
          `brightness(1) blur(0px) drop-shadow(0 0 30px ${primaryGlow(0.8)})`,
        ],
        duration: 500,
        ease: 'outExpo',
        onBegin() {
          if (logoImg) logoImg.style.visibility = 'visible';
        },
      },
      500,
    );

    // Subtle horizontal screen shake on impact
    tl.add(
      overlay,
      {
        translateX: [
          { value: 12, duration: 30 },
          { value: -12, duration: 30 },
          { value: 8, duration: 30 },
          { value: -6, duration: 30 },
          { value: 0, duration: 30 },
        ],
        ease: 'linear',
      },
      500,
    );

    // Glow orb settles to idle state
    tl.add(
      glowOrb,
      {
        scale: [1.3, 1],
        opacity: [0.8, 0.5],
        duration: 600,
        ease: 'outQuad',
      },
      600,
    );

    /* ─── Act 4: Title reveal (1800–2400ms) ─── */

    // Start continuous particle emitter after impact
    tl.add(
      particleBox,
      {
        opacity: [0, 1],
        duration: 200,
        ease: 'linear',
        onBegin() {
          startParticleEmitter();
        },
      },
      600,
    );

    // Title container slides up and fades in
    tl.add(
      titleWrap,
      {
        opacity: [0, 1],
        translateY: [20, 0],
        duration: 500,
        ease: 'outCubic',
        onBegin() {
          if (titleEl) scrambleDecode(titleEl, TITLE, 40);
        },
      },
      1000,
    );

    // tl.finished removed because we added onComplete above
  }

  /* ── Continuous particle emitter (halftone dots) ── */
  function startParticleEmitter() {
    if (!particleBox) return;
    const DOT_COLORS = [
      'var(--cui-primary)',
      'var(--cui-primary)',
      'var(--cui-primary)',
      'var(--cui-accent)',
      'var(--cui-secondary)',
    ];
    const emitInterval = setInterval(() => {
      if (!particleBox) {
        clearInterval(emitInterval);
        return;
      }
      const p = document.createElement('div');
      p.className = 'particle';
      const angle = Math.random() * Math.PI * 2;
      const dist = 80 + Math.random() * 300;
      const dur = 1000 + Math.random() * 800;
      const color = DOT_COLORS[Math.floor(Math.random() * DOT_COLORS.length)];
      p.style.setProperty('--tx', `${Math.cos(angle) * dist}px`);
      p.style.setProperty('--ty', `${Math.sin(angle) * dist}px`);
      p.style.setProperty('--delay', '0ms');
      p.style.setProperty('--dur', `${dur}ms`);
      p.style.setProperty('--size', `${2 + Math.random() * 3}px`);
      p.style.setProperty('--pcolor', color);
      // eslint-disable-next-line svelte/no-dom-manipulating -- ephemeral particle container owns no Svelte child nodes
      particleBox.appendChild(p);
      setTimeout(() => p.remove(), dur + 50);
    }, 16);
    activeIntervals.push(emitInterval);
  }

  /* ═══════════════════════════════════════════════
     PHASE 2 — IDLE  (Subtle breathing)
  ═══════════════════════════════════════════════ */
  function playIdle() {
    idleRunning = true;

    // Gentle logo breathing glow
    idleAnims.push(
      animate(logoImg, {
        filter: [
          `drop-shadow(0 0 20px ${primaryGlow(0.7)}) drop-shadow(0 0 60px ${primaryGlow(0.3)})`,
          `drop-shadow(0 0 30px ${primaryGlow(0.9)}) drop-shadow(0 0 80px ${primaryGlow(0.5)})`,
        ],
        duration: 2000,
        direction: 'alternate',
        loop: true,
        ease: 'inOutSine',
      }),
    );

    // Very subtle scale breathe
    idleAnims.push(
      animate(logoImg, {
        scale: [1, 1.015],
        duration: 2500,
        direction: 'alternate',
        loop: true,
        ease: 'inOutSine',
      }),
    );

    // Background glow pulses
    idleAnims.push(
      animate(glowOrb, {
        scale: [1, 1.1],
        opacity: [0.5, 0.65],
        duration: 3000,
        direction: 'alternate',
        loop: true,
        ease: 'inOutSine',
      }),
    );

    // Periodic scan line sweep
    idleAnims.push(
      animate(scanLine, {
        top: ['-5%', '105%'],
        opacity: [0, 0.6, 0.6, 0],
        duration: 1500,
        delay: 4000,
        loop: true,
        ease: 'linear',
      }),
    );

    // Particle emitter is already running continuously from Appear phase

    if (checkConfig) {
      checkConfig()
        .then((dest) => {
          pendingDestination = dest;
          if (idleRunning) playDisappear();
        })
        .catch(() => {
          pendingDestination = '/';
          if (idleRunning) playDisappear();
        });
    }
  }

  /* ═══════════════════════════════════════════════
     PHASE 3 — DISAPPEAR (Terminal Breach & Shatter)
  ═══════════════════════════════════════════════ */
  function playDisappear() {
    // 1. Kill ALL conflicting animations and intervals IMMEDIATELY
    idleRunning = false;
    idleAnims.forEach((a) => {
      try {
        a.pause();
      } catch {
        // ignore paused animation cleanup errors
      }
    });
    idleAnims = [];
    activeIntervals.forEach((id) => clearInterval(id));
    activeIntervals = [];

    // ─── Helper: random int in range ───
    const rand = (min: number, max: number) => Math.floor(Math.random() * (max - min + 1)) + min;

    // ─── 2. THE OVERLOAD (400ms of per-frame chaos) ───
    // We use a raw rAF loop so every single frame gets NEW random values.
    // anime.js function-based values only evaluate once — this is real chaos.
    const OVERLOAD_MS = 400;
    const glitchTargets = [logoImg, titleWrap, chromaR, chromaB].filter(Boolean);
    const startTime = performance.now();

    // Build array of filter presets to cycle through randomly
    const glitchFilters = [
      'contrast(3) brightness(5) drop-shadow(-15px 0 0 #ff00ff) drop-shadow(15px 0 0 #00ffff)',
      'contrast(2) brightness(8) drop-shadow(12px 0 0 #ff00ff) drop-shadow(-12px 0 0 #00ffff)',
      'contrast(4) brightness(3) drop-shadow(-20px 0 0 #ff00ff) drop-shadow(20px 0 0 #00ffff)',
      'contrast(1.5) brightness(10) drop-shadow(8px 0 0 #ff00ff) drop-shadow(-8px 0 0 #00ffff)',
      'contrast(5) brightness(2) drop-shadow(-10px 0 0 #ff00ff) drop-shadow(25px 0 0 #00ffff)',
      'contrast(2) brightness(6) drop-shadow(18px 0 0 #ff00ff) drop-shadow(-5px 0 0 #00ffff)',
    ];

    // Make chroma clones visible immediately
    if (chromaR) chromaR.style.opacity = '1';
    if (chromaB) chromaB.style.opacity = '1';

    function glitchFrame(now: number) {
      const elapsed = now - startTime;
      if (elapsed >= OVERLOAD_MS) {
        // Clean up inline styles after overload
        glitchTargets.forEach((el) => {
          if (el) el.style.cssText = '';
        });
        return; // stop the loop
      }

      // ── Per-frame random transforms on logo ──
      if (logoImg) {
        const tx = rand(-45, 45);
        const ty = rand(-20, 20);
        const sy = (rand(70, 140) / 100).toFixed(2);
        const skx = rand(-20, 20);
        const f = glitchFilters[rand(0, glitchFilters.length - 1)];
        logoImg.style.transform = `translateX(${tx}px) translateY(${ty}px) scaleY(${sy}) skewX(${skx}deg)`;
        logoImg.style.filter = f;
      }

      // ── Per-frame random transforms on title ──
      if (titleWrap) {
        const tx = rand(-30, 30);
        const ty = rand(-15, 15);
        const skx = rand(-12, 12);
        titleWrap.style.transform = `translateX(${tx}px) translateY(${ty}px) skewX(${skx}deg)`;
        titleWrap.style.filter = `brightness(${rand(2, 8)}) contrast(${rand(1, 4)})`;
      }

      // ── Chromatic clones jitter in opposite directions ──
      if (chromaR) {
        const offset = rand(-30, -5);
        chromaR.style.transform = `translateX(${offset}px)`;
        chromaR.style.opacity = String(Math.random() > 0.3 ? 1 : 0.4);
      }
      if (chromaB) {
        const offset = rand(5, 30);
        chromaB.style.transform = `translateX(${offset}px)`;
        chromaB.style.opacity = String(Math.random() > 0.3 ? 1 : 0.4);
      }

      requestAnimationFrame(glitchFrame);
    }
    requestAnimationFrame(glitchFrame);

    // ─── 3. THE WIPE (overlay opacity stutter + cleanup) ───
    // This runs concurrently via anime.js while the rAF loop does the chaos
    const tl = createTimeline({ autoplay: true });

    // Master container violently stutters down: 1 → 0.2 → 0.9 → 0
    tl.add(
      overlay,
      {
        opacity: [1, 0.2, 0.9, 0.15, 0.8, 0],
        duration: OVERLOAD_MS,
        ease: 'linear',
        onComplete() {
          if (overlay) overlay.style.display = 'none';
          document.body.style.overflow = '';
          onComplete?.(pendingDestination ?? '/');
          ui.finishIntro();
        },
      },
      0,
    );

    // Rings, scan-lines, particles pop out of existence instantly
    tl.add(
      [ringInner, ringOuter, scanLine, streakLine, glowOrb, particleBox],
      {
        opacity: 0,
        scale: 1.5,
        duration: 150,
        ease: 'outExpo',
      },
      0,
    );
  }

  /* ═══════════════════════════════════════════════
     MOUNT
  ═══════════════════════════════════════════════ */
  onMount(() => {
    const finishInstant = (dest: string) => {
      if (overlay) overlay.style.display = 'none';
      document.body.style.overflow = '';
      onComplete?.(dest);
      ui.finishIntro();
    };

    const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const isOperateSurface =
      window.location.pathname !== '/' && !window.location.pathname.startsWith('/setup');
    let alreadySeenThisSession = false;
    try {
      alreadySeenThisSession = sessionStorage.getItem('flasharr_intro_seen') === '1';
      sessionStorage.setItem('flasharr_intro_seen', '1');
    } catch {
      // Ignore restricted storage contexts
    }

    // DESIGN.md: No orchestrated page-load sequences on Operate surfaces, nor repeated reloads
    if (reducedMotion || isOperateSurface || alreadySeenThisSession) {
      if (checkConfig) {
        checkConfig()
          .then((dest) => finishInstant(dest))
          .catch(() => finishInstant('/'));
      } else {
        finishInstant('/');
      }
      return;
    }

    document.body.style.overflow = 'hidden';

    // Set initial states
    if (logoImg) logoImg.style.visibility = 'hidden';
    animeSet(logoImg, { opacity: 0, scale: 1.15 });
    animeSet(flashLayer, { opacity: 0 });
    animeSet(glowOrb, { opacity: 0, scale: 0 });
    animeSet(streakLine, { opacity: 0 });
    animeSet(titleWrap, { opacity: 0 });
    animeSet([ringInner, ringOuter], { scale: 0, opacity: 0 });
    animeSet(scanLine, { opacity: 0 });
    animeSet(particleBox, { opacity: 0 });
    animeSet([chromaR, chromaB], { opacity: 0 });

    playAppear();

    return () => {
      document.body.style.overflow = '';
      idleAnims.forEach((a) => {
        try {
          a.pause();
        } catch {
          // ignore paused animation cleanup errors
        }
      });
    };
  });
</script>

<!-- ═══════════════════════════════════════
     MARKUP — Simple, logo-centric layers
═══════════════════════════════════════ -->
<div class="intro-overlay" bind:this={overlay}>
  <!-- Deep space background with subtle grid -->
  <div class="bg-void"></div>

  <!-- Glow orb sits behind the logo -->
  <div class="glow-orb" bind:this={glowOrb}></div>

  <!-- Expanding impact rings -->
  <div class="ring ring-inner" bind:this={ringInner}></div>
  <div class="ring ring-outer" bind:this={ringOuter}></div>

  <!-- Horizontal light streak -->
  <div class="streak-line" bind:this={streakLine}></div>

  <!-- Scan line for idle -->
  <div class="scan-line" bind:this={scanLine}></div>

  <!-- Particle container -->
  <div class="particle-box" bind:this={particleBox}></div>

  <!-- ★ THE HERO: Logo ★ -->
  <div class="logo-wrap">
    <!-- Chromatic aberration clones (behind main logo) -->
    <img src="/images/flasharr_logo.png" alt="" class="chroma-clone chroma-r" bind:this={chromaR} />
    <img src="/images/flasharr_logo.png" alt="" class="chroma-clone chroma-b" bind:this={chromaB} />
    <!-- Main logo -->
    <img src="/images/flasharr_logo.png" alt="Flasharr" class="hero-logo" bind:this={logoImg} />
  </div>

  <!-- Title -->
  <div class="title-wrap" bind:this={titleWrap}>
    <div class="title-main" bind:this={titleEl}></div>
    <div class="title-sub">{SUBTITLE}</div>
    <div class="title-rule"></div>
  </div>

  <!-- Flash overlay -->
  <div class="flash-layer" bind:this={flashLayer}></div>
</div>

<style>
  /* ════════════ Base ════════════ */
  .intro-overlay {
    position: fixed;
    inset: 0;
    z-index: var(--cui-z-modal, 9000);
    overflow: hidden;
    background: var(--cui-surface-0);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  /* Halftone Aurora - logo-centered dot radiation */
  .bg-void {
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1.5px, transparent 1.5px);
    background-size: 10px 10px;
    opacity: 0.15;
    mask-image: radial-gradient(
      circle at 50% 45%,
      black 0%,
      rgb(0 0 0 / 0.7) 8%,
      rgb(0 0 0 / 0.3) 20%,
      rgb(0 0 0 / 0.08) 35%,
      rgb(0 0 0 / 0.02) 50%,
      transparent 70%
    );
    -webkit-mask-image: radial-gradient(
      circle at 50% 45%,
      black 0%,
      rgb(0 0 0 / 0.7) 8%,
      rgb(0 0 0 / 0.3) 20%,
      rgb(0 0 0 / 0.08) 35%,
      rgb(0 0 0 / 0.02) 50%,
      transparent 70%
    );
  }

  /* Aurora glow behind the dots - colored light pools */
  .bg-void::before {
    content: '';
    position: absolute;
    inset: -20%;
    background:
      radial-gradient(
        circle at 50% 45%,
        color-mix(in srgb, var(--cui-primary) 20%, transparent) 0%,
        transparent 35%
      ),
      radial-gradient(
        ellipse at 15% 25%,
        color-mix(in srgb, var(--cui-accent) 12%, transparent) 0%,
        transparent 40%
      ),
      radial-gradient(
        ellipse at 85% 25%,
        color-mix(in srgb, var(--cui-accent) 10%, transparent) 0%,
        transparent 40%
      ),
      radial-gradient(
        ellipse at 50% 85%,
        color-mix(in srgb, var(--cui-secondary) 8%, transparent) 0%,
        transparent 35%
      );
    filter: blur(60px);
    z-index: -1;
    animation: intro-aurora-breathe 8s ease-in-out infinite alternate;
  }

  /* Secondary dot layer - accent dots for depth */
  .bg-void::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-accent) 1px, transparent 1px);
    background-size: 14px 14px;
    background-position: 7px 7px;
    opacity: 0.06;
    mask-image: radial-gradient(
      circle at 50% 45%,
      black 0%,
      rgb(0 0 0 / 0.4) 12%,
      rgb(0 0 0 / 0.1) 25%,
      transparent 45%
    );
    -webkit-mask-image: radial-gradient(
      circle at 50% 45%,
      black 0%,
      rgb(0 0 0 / 0.4) 12%,
      rgb(0 0 0 / 0.1) 25%,
      transparent 45%
    );
    z-index: 0;
  }

  @keyframes intro-aurora-breathe {
    0% {
      transform: scale(1);
      opacity: 0.8;
    }
    100% {
      transform: scale(1.05);
      opacity: 1;
    }
  }

  /* ════════════ Glow Orb ════════════ */
  .glow-orb {
    position: absolute;
    inset: 0;
    margin: auto;
    width: min(80vmin, 700px);
    height: min(80vmin, 700px);
    border-radius: 50%;
    background: radial-gradient(
      circle,
      color-mix(in srgb, var(--cui-primary) 25%, transparent) 0%,
      color-mix(in srgb, var(--cui-primary) 8%, transparent) 40%,
      transparent 70%
    );
    filter: blur(40px);
    pointer-events: none;
  }

  /* ════════════ Impact Rings ════════════ */
  .ring {
    position: absolute;
    inset: 0;
    margin: auto;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--cui-primary) 60%, transparent);
    pointer-events: none;
  }
  .ring-inner {
    width: min(60vmin, 500px);
    height: min(60vmin, 500px);
    border-width: 2px;
    box-shadow:
      0 0 20px color-mix(in srgb, var(--cui-primary) 40%, transparent),
      inset 0 0 20px color-mix(in srgb, var(--cui-primary) 10%, transparent);
  }
  .ring-outer {
    width: min(90vmin, 800px);
    height: min(90vmin, 800px);
    border-width: 1px;
    border-color: color-mix(in srgb, var(--cui-primary) 30%, transparent);
    box-shadow: 0 0 30px color-mix(in srgb, var(--cui-primary) 20%, transparent);
  }

  /* ════════════ Light Streak ════════════ */
  .streak-line {
    position: absolute;
    top: 50%;
    left: 0;
    width: 40vw;
    height: 2px;
    transform: translateY(-50%);
    background: linear-gradient(
      90deg,
      transparent,
      color-mix(in srgb, var(--cui-primary) 30%, transparent),
      color-mix(in srgb, var(--cui-primary) 80%, transparent),
      var(--cui-text-primary),
      color-mix(in srgb, var(--cui-primary) 80%, transparent),
      color-mix(in srgb, var(--cui-primary) 30%, transparent),
      transparent
    );
    box-shadow:
      0 0 15px color-mix(in srgb, var(--cui-primary) 60%, transparent),
      0 0 40px color-mix(in srgb, var(--cui-primary) 30%, transparent);
    pointer-events: none;
  }

  /* ════════════ Scan Line (idle) ════════════ */
  .scan-line {
    position: absolute;
    left: 30%;
    right: 30%;
    height: 1px;
    background: linear-gradient(
      90deg,
      transparent,
      color-mix(in srgb, var(--cui-primary) 50%, transparent),
      transparent
    );
    box-shadow: 0 0 8px color-mix(in srgb, var(--cui-primary) 40%, transparent);
    pointer-events: none;
    opacity: 0;
  }

  /* ════════════ Particles ════════════ */
  .particle-box {
    position: absolute;
    inset: 0;
    margin: auto;
    width: 0;
    height: 0;
    pointer-events: none;
  }
  .particle-box :global(.particle) {
    position: absolute;
    width: var(--size, 3px);
    height: var(--size, 3px);
    border-radius: 0;
    background: var(--pcolor, var(--cui-primary));
    box-shadow:
      0 0 4px var(--pcolor, var(--cui-primary)),
      0 0 8px color-mix(in srgb, var(--pcolor, var(--cui-primary)) 35%, transparent);
    animation: particleFly var(--dur, 1s) var(--delay, 0ms) ease-out forwards;
  }
  @keyframes particleFly {
    0% {
      transform: translate(0, 0) scale(1);
      opacity: 1;
    }
    60% {
      opacity: 0.5;
    }
    100% {
      transform: translate(var(--tx), var(--ty)) scale(0);
      opacity: 0;
    }
  }

  /* ════════════ HERO LOGO ════════════ */
  .logo-wrap {
    position: absolute;
    inset: 0;
    margin: auto;
    z-index: 10;
    width: min(55vmin, 420px);
    height: min(55vmin, 420px);
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }
  .hero-logo {
    position: relative;
    z-index: 2;
    width: 100%;
    height: 100%;
    object-fit: contain;
    will-change: transform, filter, opacity;
  }
  .chroma-clone {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    opacity: 0;
    pointer-events: none;
    z-index: 3;
    mix-blend-mode: screen;
    will-change: transform, opacity;
  }
  .chroma-r {
    filter: brightness(2) sepia(1) hue-rotate(280deg) saturate(10);
    /* Neon Pink-Purple */
    mix-blend-mode: screen;
  }
  .chroma-b {
    filter: brightness(1.8) sepia(1) hue-rotate(180deg) saturate(8);
    /* Neon Cyan */
    mix-blend-mode: screen;
  }

  /* ════════════ Title ════════════ */
  .title-wrap {
    position: absolute;
    top: calc(50% + min(30vmin, 240px));
    left: 0;
    right: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    z-index: 10;
    text-align: center;
  }
  .title-main {
    font-family: var(--cui-font-mono);
    font-size: clamp(1.2rem, 3vw, 2rem);
    font-weight: 800;
    letter-spacing: 0.35em;
    margin-right: -0.35em;
    color: var(--cui-text-primary);
    text-align: center;
    text-shadow:
      0 0 20px color-mix(in srgb, var(--cui-primary) 80%, transparent),
      0 0 40px color-mix(in srgb, var(--cui-primary) 40%, transparent);
  }
  .title-sub {
    font-family: var(--cui-font-body);
    font-size: clamp(0.6rem, 1.2vw, 0.85rem);
    font-weight: 400;
    letter-spacing: 0.25em;
    margin-right: -0.25em;
    color: var(--cui-text-secondary);
    text-transform: uppercase;
    text-align: center;
  }
  .title-rule {
    width: min(250px, 50vw);
    height: 1px;
    margin-top: 4px;
    background: linear-gradient(
      90deg,
      transparent,
      color-mix(in srgb, var(--cui-primary) 50%, transparent),
      transparent
    );
  }

  /* ════════════ Flash ════════════ */
  .flash-layer {
    position: absolute;
    inset: 0;
    background: var(--cui-text-primary);
    z-index: 100;
    pointer-events: none;
  }
</style>
