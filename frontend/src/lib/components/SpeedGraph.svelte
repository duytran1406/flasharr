<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { Chart, registerables, type ChartConfiguration } from 'chart.js';

  Chart.register(...registerables);

  interface Props {
    data?: number[];
    labels?: string[];
    height?: number | string;
  }

  let { data = [], labels = [], height = '100%' }: Props = $props();

  let canvasEl: HTMLCanvasElement;
  let containerEl: HTMLDivElement;
  // $state so the data-sync $effect re-runs when chart is initialized (async)
  let chart = $state<Chart | null>(null);
  let resizeObserver: ResizeObserver | null = null;

  function readTokenColor(varName: string): [number, number, number] {
    const raw = getComputedStyle(document.documentElement).getPropertyValue(varName).trim();
    const cleaned = raw.startsWith('#') ? raw.slice(1) : '';
    if (cleaned.length >= 6) {
      return [
        Number.parseInt(cleaned.slice(0, 2), 16),
        Number.parseInt(cleaned.slice(2, 4), 16),
        Number.parseInt(cleaned.slice(4, 6), 16),
      ];
    }
    return [0, 243, 255];
  }

  function withAlpha([r, g, b]: [number, number, number], alpha: number): string {
    return `rgb(${r} ${g} ${b} / ${alpha})`;
  }

  function createGradient(
    ctx: CanvasRenderingContext2D,
    chartArea: { bottom: number; top: number },
    primaryRgb: [number, number, number],
  ) {
    const gradient = ctx.createLinearGradient(0, chartArea.bottom, 0, chartArea.top);
    gradient.addColorStop(0, withAlpha(primaryRgb, 0));
    gradient.addColorStop(0.2, withAlpha(primaryRgb, 0.05));
    gradient.addColorStop(0.5, withAlpha(primaryRgb, 0.15));
    gradient.addColorStop(0.8, withAlpha(primaryRgb, 0.3));
    gradient.addColorStop(1, withAlpha(primaryRgb, 0.5));
    return gradient;
  }

  onMount(() => {
    const initChart = async () => {
      await tick();
      if (!canvasEl) return;
      const ctx = canvasEl.getContext('2d');
      if (!ctx) return;

      const primaryRgb = readTokenColor('--cui-primary');
      const textRgb = readTokenColor('--cui-text-primary');
      const surfaceRgb = readTokenColor('--cui-surface-2');
      const primaryColor = withAlpha(primaryRgb, 1);
      const textColor = withAlpha(textRgb, 1);

      const config: ChartConfiguration = {
        type: 'line',
        data: {
          labels: labels.length ? [...labels] : data.map(() => ''),
          datasets: [
            {
              data: [...data],
              borderColor: primaryColor,
              borderWidth: 2.5,
              backgroundColor: (context: {
                chart: {
                  ctx: CanvasRenderingContext2D;
                  chartArea?: { top: number; bottom: number };
                };
              }) => {
                const chart = context.chart;
                const { ctx, chartArea } = chart;
                if (!chartArea) return 'transparent';
                return createGradient(ctx, chartArea, primaryRgb);
              },
              fill: true,
              tension: 0.6,
              cubicInterpolationMode: 'monotone',
              pointRadius: (context: { dataIndex: number; dataset: { data: unknown[] } }) => {
                const index = context.dataIndex;
                const value = Number(context.dataset.data[index] ?? 0);
                const max = Math.max(...context.dataset.data.map((n) => Number(n ?? 0)));
                return value === max && value > 0 ? 4 : 0;
              },
              pointBackgroundColor: textColor,
              pointBorderColor: primaryColor,
              pointBorderWidth: 2,
              pointHoverRadius: 6,
              pointHoverBackgroundColor: primaryColor,
              pointHoverBorderColor: textColor,
              pointHoverBorderWidth: 2,
              capBezierPoints: true,
            },
          ],
        },
        options: {
          responsive: true,
          maintainAspectRatio: false,
          layout: {
            padding: {
              top: 15,
              bottom: 5,
              left: 0,
              right: 0,
            },
          },
          interaction: {
            intersect: false,
            mode: 'index',
          },
          plugins: {
            legend: { display: false },
            tooltip: {
              enabled: true,
              backgroundColor: withAlpha(surfaceRgb, 0.92),
              titleColor: primaryColor,
              titleFont: { size: 10, weight: 'bold' },
              bodyColor: textColor,
              bodyFont: { size: 12, family: 'JetBrains Mono, monospace' },
              borderColor: withAlpha(primaryRgb, 0.25),
              borderWidth: 1,
              padding: 10,
              displayColors: false,
              caretSize: 0,
              callbacks: {
                label: (context) => {
                  const val = context.parsed.y;
                  return val !== null ? `${val.toFixed(2)} MB/s` : '0.00 MB/s';
                },
              },
            },
          },
          scales: {
            x: {
              display: false,
            },
            y: {
              display: true,
              grid: {
                color: withAlpha(primaryRgb, 0.08),
                drawTicks: false,
                lineWidth: 0.75,
              },
              ticks: {
                display: false,
              },
              border: {
                display: false,
                dash: [4, 4],
              },
              min: 0,
              suggestedMax: 10,
            },
          },
          animations: {
            y: {
              duration: 1000,
              easing: 'easeInOutQuart',
            },
            tension: {
              duration: 1000,
              easing: 'linear',
              from: 0.3,
              to: 0.6,
            },
          },
        },
      };

      chart = new Chart(ctx, config); // triggers the $effect below via $state reactivity

      // Watch for container resize — Chart.js needs explicit resize() when
      // the canvas parent starts at 0px and expands later (flex/grid layouts).
      resizeObserver = new ResizeObserver(() => {
        if (chart) {
          chart.resize();
        }
      });
      if (containerEl) resizeObserver.observe(containerEl);
    };

    initChart();

    return () => {
      resizeObserver?.disconnect();
      chart?.destroy();
    };
  });

  // Update chart when data changes OR when chart is first initialized.
  // chart is $state so this effect re-runs when the async initChart() sets it,
  // meaning any data that arrived before the chart was ready is applied immediately.
  $effect(() => {
    if (!chart || !data) return;

    chart.data.labels = labels.length ? [...labels] : data.map(() => '');
    chart.data.datasets[0].data = [...data];

    const maxVal = Math.max(...data, 1);
    if (chart.options.scales?.y) {
      chart.options.scales.y.suggestedMax = maxVal * 1.3;
    }

    // "none" = skip per-update animation so live ticks are instant, not jittery
    chart.update('none');
  });
  const isIdle = $derived(data.length === 0 || data.every((v) => !v || v <= 0.005));
</script>

<div
  class="speed-chart-container"
  style="height: {typeof height === 'number' ? height + 'px' : height};"
  bind:this={containerEl}
>
  <div class="chart-glow"></div>
  {#if isIdle}
    <div class="idle-baseline" aria-hidden="true">
      <span class="idle-pill">STANDBY · ENGINE READY</span>
    </div>
  {/if}
  <canvas bind:this={canvasEl}></canvas>
</div>

<style>
  .speed-chart-container {
    width: 100%;
    height: 100%;
    position: relative;
    min-height: 100px;
    background: var(--cui-input-bg);
    border: 1px solid var(--cui-glass-border);
    border-radius: var(--cui-radius-control, 8px);
    overflow: hidden;
  }

  .idle-baseline {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    z-index: 2;
  }

  .idle-baseline::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 6px;
    height: 1px;
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--cui-primary) 45%, transparent) 20%,
      color-mix(in srgb, var(--cui-primary) 65%, transparent) 50%,
      color-mix(in srgb, var(--cui-primary) 45%, transparent) 80%,
      transparent 100%
    );
    box-shadow: 0 0 10px color-mix(in srgb, var(--cui-primary) 35%, transparent);
  }

  .idle-pill {
    font-family: var(--cui-font-mono);
    font-size: 0.54rem;
    font-weight: 800;
    letter-spacing: 0.16em;
    color: var(--cui-text-tertiary);
    padding: 3px 8px;
    border-radius: var(--cui-radius-full);
    background: color-mix(in srgb, var(--cui-surface-0) 55%, transparent);
    border: 1px solid var(--cui-glass-border);
  }

  .speed-chart-container::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.03;
    pointer-events: none;
    mask-image: linear-gradient(to top, black 0%, transparent 75%);
    -webkit-mask-image: linear-gradient(to top, black 0%, transparent 75%);
  }

  .chart-glow {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    height: 40px;
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--cui-primary) 5%, transparent),
      transparent
    );
    pointer-events: none;
  }

  canvas {
    filter: drop-shadow(0 0 10px color-mix(in srgb, var(--cui-primary) 20%, transparent));
  }
</style>
