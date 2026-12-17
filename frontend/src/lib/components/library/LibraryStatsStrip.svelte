<!-- Lucian UX/UI Prompt #426 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#426 -->
<script lang="ts">
  import { formatDiskSize } from '$lib/stores/arr';

  export interface SeriesLibraryStats {
    count: number;
    totalEps: number;
    fileEps: number;
    missing: number;
    totalSize: number;
  }

  export interface MovieLibraryStats {
    count: number;
    withFile: number;
    missing: number;
    totalSize: number;
  }

  interface Props {
    activeTab: 'tv' | 'movies' | 'collections';
    seriesStats: SeriesLibraryStats;
    movieStats: MovieLibraryStats;
    collectionsCount: number;
    collectionMovieCount: number;
  }

  let { activeTab, seriesStats, movieStats, collectionsCount, collectionMovieCount }: Props =
    $props();

  interface StatCell {
    label: string;
    value: string;
    warn?: boolean;
  }

  const cells = $derived.by<StatCell[]>(() => {
    if (activeTab === 'tv') {
      return [
        { label: 'SERIES', value: String(seriesStats.count) },
        { label: 'EPISODES', value: `${seriesStats.fileEps}/${seriesStats.totalEps}` },
        { label: 'MISSING', value: String(seriesStats.missing), warn: true },
        { label: 'SIZE', value: formatDiskSize(seriesStats.totalSize) },
      ];
    } else if (activeTab === 'movies') {
      return [
        { label: 'MOVIES', value: String(movieStats.count) },
        { label: 'DOWNLOADED', value: String(movieStats.withFile) },
        { label: 'MISSING', value: String(movieStats.missing), warn: true },
        { label: 'SIZE', value: formatDiskSize(movieStats.totalSize) },
      ];
    }
    return [
      { label: 'COLLECTIONS', value: String(collectionsCount) },
      { label: 'MOVIES', value: String(collectionMovieCount) },
    ];
  });

  let root: HTMLUListElement;
  let shown = false;
  const DIG = '01234567890123456789'
    .split('')
    .map((d) => `<b>${d}</b>`)
    .join('');

  interface ColRef {
    el: HTMLSpanElement;
    digit: number;
  }
  let colRefs: Record<string, ColRef[] | undefined> = {};

  function buildCols(li: HTMLElement, value: string, key: string): void {
    const n = li.querySelector('.u426-n');
    if (!n) return;
    n.innerHTML = '';
    const cols: ColRef[] = [];
    let k = 0;
    value.split('').forEach((ch) => {
      if (/\d/.test(ch)) {
        const c = document.createElement('span');
        c.className = 'u426-col';
        c.innerHTML = `<span>${DIG}</span>`;
        const inner = c.firstChild as HTMLSpanElement;
        inner.style.setProperty('--k', String(k++));
        inner.setAttribute('data-d', ch);
        n.appendChild(c);
        cols.push({ el: inner, digit: parseInt(ch) });
      } else {
        const i = document.createElement('i');
        i.textContent = ch;
        n.appendChild(i);
      }
    });
    colRefs[key] = cols;
  }

  function roll(cols: ColRef[], from: number | null) {
    cols.forEach((c) => {
      c.el.style.transition = 'none';
      c.el.style.setProperty('--d', String(from === null ? c.digit : from));
    });
    void root?.offsetWidth;
    cols.forEach((c) => {
      c.el.style.transition = '';
      c.el.style.setProperty('--d', String(c.digit + 10));
    });
  }

  function reveal() {
    if (shown) return;
    shown = true;
    const rm = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    for (const cols of Object.values(colRefs)) {
      if (!cols) continue;
      if (rm) {
        cols.forEach((c) => c.el.style.setProperty('--d', String(c.digit + 10)));
      } else {
        roll(cols, 0);
      }
    }
  }

  // ponytail: reveal on mount - strip sits above the fold; add IntersectionObserver if moved below it.
  $effect(() => {
    void cells;
    const tab = activeTab;
    shown = false;
    colRefs = {};
    const id = requestAnimationFrame(() => {
      const lis = root?.querySelectorAll<HTMLElement>('.u426-c');
      lis?.forEach((li, i) => {
        const key = `${tab}-${i}`;
        const value = li.getAttribute('data-v') || '';
        buildCols(li, value, key);
      });
      reveal();
    });
    return () => cancelAnimationFrame(id);
  });

  const hoverBusy: Record<number, number | undefined> = {};

  function handleHover(index: number) {
    if (!shown) return;
    const rm = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (rm) return;
    const now = Date.now();
    if (now - (hoverBusy[index] ?? 0) < 900) return;
    hoverBusy[index] = now;
    const key = `${activeTab}-${index}`;
    const cols = colRefs[key];
    if (cols) roll(cols, null);
  }
</script>

<ul class="u426-cd" bind:this={root}>
  {#each cells as cell, i (cell.label)}
    <li
      class="u426-c"
      class:warn={cell.warn}
      data-v={cell.value}
      aria-label="{cell.value} {cell.label}"
      onpointerenter={() => handleHover(i)}
    >
      <span class="u426-n" aria-hidden="true"></span>
      <small>{cell.label}</small>
    </li>
  {/each}
</ul>

<style>
  /* --ux-* mapped onto Flasharr Cyber-Dark Elite tokens */
  .u426-cd {
    --ux-surface: var(--cui-surface-2);
    --ux-line: var(--cui-glass-border);
    --ux-line-2: color-mix(in srgb, var(--cui-text-primary) 14%, transparent);
    --ux-ink-3: var(--cui-text-tertiary);
    position: relative;
    display: flex;
    flex-shrink: 0;
    gap: 0;
    margin: var(--cui-space-xs) var(--cui-space-md) 0;
    padding: 14px 8px;
    border-radius: var(--cui-radius-card, 12px);
    border: 1px solid var(--ux-line);
    background: var(--ux-surface);
    box-shadow: var(--cui-shadow-glass);
    list-style: none;
    flex-wrap: wrap;
    justify-content: center;
    overflow: hidden;
  }

  .u426-cd::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-accent) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.025;
    pointer-events: none;
    mask-image: linear-gradient(to left, black 0%, transparent 70%);
    -webkit-mask-image: linear-gradient(to left, black 0%, transparent 70%);
  }

  .u426-c {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 4px 16px;
    cursor: default;
    flex: 1;
    min-width: 80px;
  }

  .u426-c + .u426-c::before {
    content: '';
    position: absolute;
    left: 0;
    top: 4px;
    bottom: 4px;
    width: 1px;
    background: var(--ux-line-2);
  }

  .u426-n {
    display: flex;
    align-items: center;
    height: 30px;
    font-size: 24px;
    line-height: 30px;
    font-weight: 850;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
  }

  .u426-n :global(i) {
    font-style: normal;
  }

  /* Digit column styles are set inline by buildCols() (dynamic DOM). */
  .u426-c :global(.u426-col) {
    display: block;
    height: 30px;
    overflow: hidden;
  }

  .u426-c :global(.u426-col > span) {
    display: flex;
    flex-direction: column;
    transform: translateY(calc(var(--d, 0) * -30px));
    transition: transform 0.55s cubic-bezier(0.25, 1, 0.5, 1);
    transition-delay: calc(var(--k, 0) * 28ms);
  }

  .u426-c :global(.u426-col b) {
    display: block;
    flex: 0 0 30px;
    height: 30px;
    line-height: 30px;
    padding: 0 0.5px;
    font-weight: inherit;
    text-align: center;
  }

  .u426-c small {
    font-size: 0.64rem;
    font-weight: 800;
    letter-spacing: 0.1em;
    color: var(--ux-ink-3);
    text-transform: uppercase;
  }

  .u426-c.warn small {
    color: var(--cui-score-suboptimal);
  }

  .u426-c.warn .u426-n {
    color: var(--cui-score-suboptimal);
  }

  @media (max-width: 768px) {
    .u426-cd {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      margin: var(--cui-space-xs) 0.75rem 0;
      padding: 10px 6px;
      gap: 6px 0;
    }

    .u426-c {
      padding: 4px 8px;
      min-width: 0;
    }

    .u426-c:nth-child(odd)::before {
      display: none;
    }

    .u426-n {
      font-size: 18px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .u426-c :global(.u426-col > span) {
      transition: none !important;
    }
  }
</style>
