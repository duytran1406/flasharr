<script lang="ts">
  import { onMount } from "svelte";
  import { animate, createTimeline, set as animeSet } from "@media-set/core-ui/animations";
  import { ui } from "$lib/stores/ui.svelte";

  interface Props {
    checkConfig?: () => Promise<string>;
    onComplete?: (destination: string) => void;
  }
  let { checkConfig, onComplete }: Props = $props();

  let pendingDestination: string | null = null;
  let mounted = true;
  let appeared = false;
  let appear: ReturnType<typeof createTimeline> | undefined;
  let exit: ReturnType<typeof createTimeline> | undefined;
  let frameId = 0;
  const intervals = new Set<number>();

  function finish() {
    if (!mounted) return;
    onComplete?.(pendingDestination ?? "/");
    ui.finishIntro();
  }

  function stopIntervals() {
    intervals.forEach((id) => window.clearInterval(id));
    intervals.clear();
  }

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

  const idleAnims: ReturnType<typeof animate>[] = [];

  const cyan = (percent: number) => `color-mix(in srgb, var(--cui-primary) ${percent}%, transparent)`;
  const TITLE = "FLASHARR";
  const SUBTITLE = "Fshare × Arr Media Suite";
  const GLITCH_CHARS = "!<>-_\\/[]{}—=+*^?#_01";

  /* ── Scramble text decode ── */
  function scrambleDecode(el: HTMLElement, text: string, speed = 30) {
    let frame = 0;
    const id = window.setInterval(() => {
      el.textContent = text
        .split("")
        .map((ch, i) =>
          i < frame
            ? ch
            : GLITCH_CHARS[Math.floor(Math.random() * GLITCH_CHARS.length)],
        )
        .join("");
      if (frame >= text.length) {
        clearInterval(id);
        intervals.delete(id);
      }
      frame += 1;
    }, speed);
    intervals.add(id);
  }

  /* ═══════════════════════════════════════════════
     PHASE 1 — APPEAR  (Cinema-grade logo reveal)
  ═══════════════════════════════════════════════ */
  function playAppear() {
    const tl = (appear = createTimeline({ autoplay: false, onComplete: playIdle }));

    /* ─── Act 1: Darkness & anticipation (0–800ms) ─── */

    // A thin horizontal light streak races across the screen left→right
    tl.add(
      streakLine,
      {
        translateX: ["-110vw", "110vw"],
        opacity: [0, 1, 1, 0],
        scaleY: [0.5, 1, 1, 0.5],
        duration: 700,
        ease: "inOutQuart",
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
        ease: "outQuad",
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
        ease: "outQuad",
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
        ease: "outCubic",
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
        ease: "outCubic",
      },
      550,
    );

    // VIBRANT GLITCH ENTRY (Sync with Logo Slam)
    tl.add(
      [chromaR, chromaB],
      {
        opacity: [0, 1, 0.4, 0.8, 0],
        translateX: () =>
          (Math.random() > 0.5 ? 1 : -1) * (Math.random() * 15 + 5),
        duration: 450,
        ease: "linear",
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
          "brightness(30) blur(20px)",
          "brightness(8) blur(10px)",
          `brightness(1) blur(0px) drop-shadow(0 0 30px ${cyan(80)})`,
        ],
        duration: 500,
        ease: "outExpo",
        onBegin() {
          if (logoImg) logoImg.style.visibility = "visible";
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
        ease: "linear",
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
        ease: "outQuad",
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
        ease: "linear",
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
        ease: "outCubic",
        onBegin() {
          if (titleEl) scrambleDecode(titleEl, TITLE, 40);
        },
      },
      1000,
    );

    tl.play();
  }

  /* ── Continuous particle emitter (halftone dots) ── */
  function startParticleEmitter() {
    if (!particleBox) return;
    const DOT_COLORS = ["var(--cui-primary)", "var(--cui-primary)", "var(--cui-primary)", "#a855f7", "#ec4899"];
    let emitted = 0;
    const emitInterval = window.setInterval(() => {
      if (++emitted > 60) {
        window.clearInterval(emitInterval);
        intervals.delete(emitInterval);
        return;
      }
      const p = document.createElement("div");
      p.className = "particle";
      const angle = Math.random() * Math.PI * 2;
      const dist = 80 + Math.random() * 300;
      const dur = 1000 + Math.random() * 800;
      const color = DOT_COLORS[Math.floor(Math.random() * DOT_COLORS.length)];
      p.style.setProperty("--tx", `${Math.cos(angle) * dist}px`);
      p.style.setProperty("--ty", `${Math.sin(angle) * dist}px`);
      p.style.setProperty("--delay", "0ms");
      p.style.setProperty("--dur", `${dur}ms`);
      p.style.setProperty("--size", `${2 + Math.random() * 3}px`);
      p.style.setProperty("--pcolor", color);
      particleBox.appendChild(p);
      p.addEventListener("animationend", () => p.remove(), { once: true });
    },
      16
    );
    intervals.add(emitInterval);
  }

  /* ═══════════════════════════════════════════════
     PHASE 2 — IDLE  (Subtle breathing)
  ═══════════════════════════════════════════════ */
  function playIdle() {
    appeared = true;
    if (pendingDestination !== null) {
      playDisappear();
      return;
    }

    // Gentle logo breathing glow
    idleAnims.push(
      animate(logoImg, {
        filter: [
          `drop-shadow(0 0 20px ${cyan(70)}) drop-shadow(0 0 60px ${cyan(30)})`,
          `drop-shadow(0 0 30px ${cyan(90)}) drop-shadow(0 0 80px ${cyan(50)})`,
        ],
        duration: 2000,
        alternate: true,
        ease: "inOutSine",
      }),
    );

    // Very subtle scale breathe
    idleAnims.push(
      animate(logoImg, {
        scale: [1, 1.015],
        duration: 2500,
        alternate: true,
        ease: "inOutSine",
      }),
    );

    // Background glow pulses
    idleAnims.push(
      animate(glowOrb, {
        scale: [1, 1.1],
        opacity: [0.5, 0.65],
        duration: 3000,
        alternate: true,
        ease: "inOutSine",
      }),
    );

    // Periodic scan line sweep
    idleAnims.push(
      animate(scanLine, {
        translateY: ["-5vh", "105vh"],
        opacity: [0, 0.6, 0.6, 0],
        duration: 1500,
        delay: 750,
        ease: "linear",
      }),
    );


  }

  /* ═══════════════════════════════════════════════
     PHASE 3 — DISAPPEAR (Terminal Breach & Shatter)
  ═══════════════════════════════════════════════ */
  function playDisappear() {
    idleAnims.forEach((animation) => animation.cancel());
    stopIntervals();

    // ─── Helper: random int in range ───
    const rand = (min: number, max: number) =>
      Math.floor(Math.random() * (max - min + 1)) + min;

    // ─── 2. THE OVERLOAD (400ms of per-frame chaos) ───
    // We use a raw rAF loop so every single frame gets NEW random values.
    // anime.js function-based values only evaluate once — this is real chaos.
    const OVERLOAD_MS = 400;
    const glitchTargets = [logoImg, titleWrap, chromaR, chromaB].filter(
      Boolean,
    );
    const startTime = performance.now();

    // Make chroma clones visible immediately
    if (chromaR) chromaR.style.opacity = "1";
    if (chromaB) chromaB.style.opacity = "1";

    function glitchFrame(now: number) {
      const elapsed = now - startTime;
      if (elapsed >= OVERLOAD_MS) {
        // Clean up inline styles after overload
        glitchTargets.forEach((el) => {
          if (el) el.style.cssText = "";
        });
        return; // stop the loop
      }

      // ── Per-frame random transforms on logo ──
      if (logoImg) {
        const tx = rand(-45, 45);
        const ty = rand(-20, 20);
        const sy = (rand(70, 140) / 100).toFixed(2);
        const skx = rand(-20, 20);
        logoImg.style.transform = `translateX(${tx}px) translateY(${ty}px) scaleY(${sy}) skewX(${skx}deg)`;
      }

      // ── Per-frame random transforms on title ──
      if (titleWrap) {
        const tx = rand(-30, 30);
        const ty = rand(-15, 15);
        const skx = rand(-12, 12);
        titleWrap.style.transform = `translateX(${tx}px) translateY(${ty}px) skewX(${skx}deg)`;
      }

      // ── Chromatic clones jitter in opposite directions ──
      if (chromaR) {
        const offset = rand(-30, -5);
        chromaR.style.transform = `translateX(${offset}px)`;
      }
      if (chromaB) {
        const offset = rand(5, 30);
        chromaB.style.transform = `translateX(${offset}px)`;
      }

      frameId = requestAnimationFrame(glitchFrame);
    }
    frameId = requestAnimationFrame(glitchFrame);

    // ─── 3. THE WIPE (overlay opacity stutter + cleanup) ───
    // This runs concurrently via anime.js while the rAF loop does the chaos
    const tl = (exit = createTimeline({ autoplay: false, onComplete: finish }));

    // Keep the chromatic shatter, without the original full-screen strobe.
    tl.add(
      overlay,
      {
        opacity: [1, 0],
        duration: OVERLOAD_MS,
        ease: "linear",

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
        ease: "outExpo",
      },
      0,
    );
    tl.play();
  }

  /* ═══════════════════════════════════════════════
     MOUNT
  ═══════════════════════════════════════════════ */
  onMount(() => {
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const overflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";

    void Promise.resolve()
      .then(() => checkConfig?.() ?? "/")
      .catch(() => "/")
      .then((destination) => {
        if (!mounted) return;
        pendingDestination = destination;
        if (reducedMotion) finish();
        else if (appeared) playDisappear();
      });

    // Set initial states only for the animated intro.
    if (!reducedMotion) {
      if (logoImg) logoImg.style.visibility = "hidden";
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
    }

    return () => {
      mounted = false;
      document.body.style.overflow = overflow;
      appear?.cancel();
      exit?.cancel();
      idleAnims.forEach((animation) => animation.cancel());
      stopIntervals();
      cancelAnimationFrame(frameId);
    };
  });
</script>

<!-- ═══════════════════════════════════════
     MARKUP — Simple, logo-centric layers
═══════════════════════════════════════ -->
<div class="intro-overlay" role="status" aria-label="Starting Flasharr" bind:this={overlay}>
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
    <img
      src="/images/flasharr_logo.png"
      alt=""
      class="chroma-clone chroma-r"
      bind:this={chromaR}
    />
    <img
      src="/images/flasharr_logo.png"
      alt=""
      class="chroma-clone chroma-b"
      bind:this={chromaB}
    />
    <!-- Main logo -->
    <img
      src="/images/flasharr_logo.png"
      alt=""
      class="hero-logo"
      bind:this={logoImg}
    />
  </div>

  <!-- Title -->
  <div class="title-wrap" bind:this={titleWrap}>
    <div class="title-main" aria-hidden="true" bind:this={titleEl}>{TITLE}</div>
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
    z-index: var(--cui-z-modal);
    overflow: hidden;
    background: #020509;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  /* Halftone Aurora — logo-centered dot radiation */
  .bg-void {
    position: absolute;
    inset: 0;
    /* Primary halftone dot field — cyan dots radiating from center */
    background-image: radial-gradient(circle, var(--cui-primary) 1.5px, transparent 1.5px);
    background-size: 10px 10px;
    opacity: 0.15;
    mask-image: radial-gradient(
      circle at 50% 45%,
      black 0%,
      rgba(0, 0, 0, 0.7) 8%,
      rgba(0, 0, 0, 0.3) 20%,
      rgba(0, 0, 0, 0.08) 35%,
      rgba(0, 0, 0, 0.02) 50%,
      transparent 70%
    );
    -webkit-mask-image: radial-gradient(
      circle at 50% 45%,
      black 0%,
      rgba(0, 0, 0, 0.7) 8%,
      rgba(0, 0, 0, 0.3) 20%,
      rgba(0, 0, 0, 0.08) 35%,
      rgba(0, 0, 0, 0.02) 50%,
      transparent 70%
    );
  }

  /* Aurora glow behind the dots — colored light pools */
  .bg-void::before {
    content: "";
    position: absolute;
    inset: -20%;
    background: radial-gradient(
        circle at 50% 45%,
        color-mix(in srgb, var(--cui-primary) 20%, transparent) 0%,
        transparent 35%
      ),
      radial-gradient(
        ellipse at 15% 25%,
        rgba(168, 85, 247, 0.12) 0%,
        transparent 40%
      ),
      radial-gradient(
        ellipse at 85% 25%,
        rgba(168, 85, 247, 0.1) 0%,
        transparent 40%
      ),
      radial-gradient(
        ellipse at 50% 85%,
        rgba(236, 72, 153, 0.08) 0%,
        transparent 35%
      );
    filter: blur(60px);
    z-index: -1;
    animation: intro-aurora-breathe 4s ease-in-out both;
  }

  /* Secondary dot layer — larger purple dots for depth */
  .bg-void::after {
    content: "";
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, #a855f7 1px, transparent 1px);
    background-size: 14px 14px;
    background-position: 7px 7px; /* offset from primary dots */
    opacity: 0.06;
    mask-image: radial-gradient(
      circle at 50% 45%,
      black 0%,
      rgba(0, 0, 0, 0.4) 12%,
      rgba(0, 0, 0, 0.1) 25%,
      transparent 45%
    );
    -webkit-mask-image: radial-gradient(
      circle at 50% 45%,
      black 0%,
      rgba(0, 0, 0, 0.4) 12%,
      rgba(0, 0, 0, 0.1) 25%,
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
      rgba(0, 150, 200, 0.08) 40%,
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
      #fff,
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
    top: 0;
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
    border-radius: 2px; /* square dots, slightly rounded */
    background: var(--pcolor, var(--cui-primary));
    box-shadow:
      0 0 4px var(--pcolor, var(--cui-primary)),
      0 0 8px var(--pcolor, color-mix(in srgb, var(--cui-primary) 30%, transparent));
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
    font-family: "JetBrains Mono", "SF Mono", "Fira Code", monospace;
    font-size: clamp(1.2rem, 3vw, 2rem);
    font-weight: 800;
    letter-spacing: 0.35em;
    margin-right: -0.35em; /* CANCELS the trailing letter-spacing gap for visual centering */
    color: #fff;
    text-align: center;
    text-shadow:
      0 0 20px color-mix(in srgb, var(--cui-primary) 80%, transparent),
      0 0 40px color-mix(in srgb, var(--cui-primary) 40%, transparent);
  }
  .title-sub {
    font-family: "Inter", "Segoe UI", sans-serif;
    font-size: clamp(0.6rem, 1.2vw, 0.85rem);
    font-weight: 400;
    letter-spacing: 0.25em;
    margin-right: -0.25em; /* CANCELS the trailing letter-spacing */
    color: rgba(225, 225, 230, 0.6);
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

  @media (prefers-reduced-motion: no-preference) {
    .hero-logo, .title-wrap, .streak-line, .glow-orb {
      opacity: 0;
    }
  }

  /* ════════════ Flash ════════════ */
  .flash-layer {
    position: absolute;
    inset: 0;
    opacity: 0;
    background: #fff;
    z-index: 100;
    pointer-events: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .bg-void::before {
      animation: none;
    }
  }
</style>
