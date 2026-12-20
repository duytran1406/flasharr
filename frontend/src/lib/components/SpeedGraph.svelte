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
    gradient.addColorStop(0.25, withAlpha(primaryRgb, 0.06));
    gradient.addColorStop(0.55, withAlpha(primaryRgb, 0.16));
    gradient.addColorStop(0.85, withAlpha(primaryRgb, 0.32));
    gradient.addColorStop(1, withAlpha(primaryRgb, 0.48));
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
              borderWidth: 2.25,
              backgroundColor: (context: {
                chart: {
                  ctx: CanvasRenderingContext2D;
                  chartArea?: { top: number; bottom: number };
                };
              }) => {
                const { ctx: chartCtx, chartArea } = context.chart;
                if (!chartArea) return 'transparent';
                return createGradient(chartCtx, chartArea, primaryRgb);
              },
              fill: true,
              tension: 0.55,
              cubicInterpolationMode: 'monotone',
              pointRadius: (context: { dataIndex: number; dataset: { data: unknown[] } }) => {
                const index = context.dataIndex;
                const len = context.dataset.data.length;
                const value = Number(context.dataset.data[index] ?? 0);
                if (index === len - 1 && value > 0) return 3.5;
                const max = Math.max(...context.dataset.data.map((n) => Number(n ?? 0)));
                return value === max && value > 0 ? 3.5 : 0;
              },
              pointBackgroundColor: textColor,
              pointBorderColor: primaryColor,
              pointBorderWidth: 2,
              pointHoverRadius: 5,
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
              top: 10,
              bottom: 18,
              left: 0,
              right: 2,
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
              backgroundColor: withAlpha(surfaceRgb, 0.94),
              titleColor: primaryColor,
              titleFont: { size: 10, weight: 'bold' },
              bodyColor: textColor,
              bodyFont: { size: 12, family: 'JetBrains Mono, monospace' },
              borderColor: withAlpha(primaryRgb, 0.25),
              borderWidth: 1,
              padding: 8,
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
                color: withAlpha(textRgb, 0.045),
                drawTicks: false,
                lineWidth: 0.6,
              },
              ticks: {
                display: false,
              },
              border: {
                display: false,
              },
              min: 0,
              suggestedMax: 10,
            },
          },
          animations: {
            y: {
              duration: 750,
              easing: 'easeInOutQuart',
            },
          },
        },
      };

      chart = new Chart(ctx, config);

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

  $effect(() => {
    if (!chart || !data) return;

    chart.data.labels = labels.length ? [...labels] : data.map(() => '');
    chart.data.datasets[0].data = [...data];

    const maxVal = Math.max(...data, 1);
    if (chart.options.scales?.y) {
      chart.options.scales.y.suggestedMax = maxVal * 1.3;
    }

    chart.update('none');
  });
</script>

<div
  class="speed-chart-container"
  style="height: {typeof height === 'number' ? height + 'px' : height};"
  bind:this={containerEl}
>
  <div class="chart-glow" aria-hidden="true"></div>
  <canvas bind:this={canvasEl}></canvas>
  <div class="chart-axis-labels" aria-hidden="true">
    <span>-30s</span>
    <span>-15s</span>
    <span>NOW</span>
  </div>
</div>

<style>
  .speed-chart-container {
    width: 100%;
    height: 100%;
    position: relative;
    min-height: 92px;
    overflow: hidden;
  }

  .speed-chart-container::after {
    content: '';
    position: absolute;
    inset: 0;
    background-image: radial-gradient(circle, var(--cui-primary) 1px, transparent 1px);
    background-size: 8px 8px;
    opacity: 0.035;
    pointer-events: none;
    mask-image: linear-gradient(to top, black 0%, transparent 72%);
    -webkit-mask-image: linear-gradient(to top, black 0%, transparent 72%);
  }

  .chart-glow {
    position: absolute;
    bottom: 0;
    left: 0;
    right: 0;
    height: 44px;
    background: linear-gradient(
      to top,
      color-mix(in srgb, var(--cui-primary) 6%, transparent),
      transparent
    );
    pointer-events: none;
  }

  canvas {
    filter: drop-shadow(0 0 10px color-mix(in srgb, var(--cui-primary) 24%, transparent));
  }

  .chart-axis-labels {
    position: absolute;
    left: 2px;
    right: 2px;
    bottom: 2px;
    display: flex;
    justify-content: space-between;
    pointer-events: none;
    font-family: var(--cui-font-mono);
    font-variant-numeric: tabular-nums;
    font-size: 0.52rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: var(--cui-text-tertiary);
    opacity: 0.65;
  }
</style>
