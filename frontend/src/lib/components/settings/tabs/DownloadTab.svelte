<script lang="ts">
  import { resolve } from '$app/paths';
  import { Button } from '@media-set/core-ui';
  import { systemStore } from '$lib/stores/system';

  interface Props {
    initialDirectory: string;
    initialConcurrency: number;
    initialSegments: number;
    initialReassign: number;
    initialAutoSpeedUp: boolean;
  }
  let {
    initialDirectory,
    initialConcurrency,
    initialSegments,
    initialReassign,
    initialAutoSpeedUp,
  }: Props = $props();

  let downloadPath = $state(initialDirectory);
  let concurrency = $state(initialConcurrency);
  let segmentsPerFile = $state(initialSegments);
  let maxReassignKib = $state(initialReassign);
  let autoSpeedUp = $state(initialAutoSpeedUp);
  let savedDownloadPath = $state(initialDirectory);
  let savedConcurrency = $state(initialConcurrency);
  let savedSegments = $state(initialSegments);
  let savedReassign = $state(initialReassign);
  let savedAutoSpeedUp = $state(initialAutoSpeedUp);
  let downloadMessage = $state('');
  let savingDownload = $state(false);
  let downloadError = $state('');

  function handleSliderPointerDown(event: PointerEvent) {
    const slider = event.currentTarget as HTMLElement;
    slider.setPointerCapture(event.pointerId);
    setConcurrencyFromPointer(event, slider);
  }
  function handleSliderPointerMove(event: PointerEvent) {
    const slider = event.currentTarget as HTMLElement;
    if (slider.hasPointerCapture(event.pointerId)) setConcurrencyFromPointer(event, slider);
  }
  function handleSliderPointerUp(event: PointerEvent) {
    const slider = event.currentTarget as HTMLElement;
    if (slider.hasPointerCapture(event.pointerId)) slider.releasePointerCapture(event.pointerId);
  }
  function handleSliderKeydown(event: KeyboardEvent) {
    const steps: Record<string, number> = {
      ArrowRight: 1,
      ArrowUp: 1,
      ArrowLeft: -1,
      ArrowDown: -1,
    };
    if (event.key === 'Home') concurrency = 1;
    else if (event.key === 'End') concurrency = 10;
    else if (steps[event.key])
      concurrency = Math.min(10, Math.max(1, concurrency + steps[event.key]));
    else return;
    event.preventDefault();
  }
  function setConcurrencyFromPointer(event: PointerEvent, slider: HTMLElement) {
    const rect = slider.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
    concurrency = Math.round(ratio * 9) + 1;
  }

  function validateDownloadSettings(): string {
    if (!downloadPath.trim().startsWith('/')) return 'Download path must be absolute.';
    if (!Number.isInteger(Number(concurrency)) || concurrency < 1 || concurrency > 10)
      return 'Concurrency must be between 1 and 10.';
    if (!Number.isInteger(Number(segmentsPerFile)) || segmentsPerFile < 1 || segmentsPerFile > 16)
      return 'Connections per file must be between 1 and 16.';
    if (
      !Number.isInteger(Number(maxReassignKib)) ||
      maxReassignKib < 64 ||
      maxReassignKib > 65536
    )
      return 'Reassignment floor must be between 64 and 65536 KiB.';
    return '';
  }

  async function saveDownloadConfig() {
    downloadError = validateDownloadSettings();
    if (downloadError) return;
    savingDownload = true;
    downloadMessage = '';
    const result = await systemStore.saveDownloadSettings({
      directory: downloadPath.trim(),
      max_concurrent: Number(concurrency),
      segments_per_file: Number(segmentsPerFile),
      max_reassign_kib: Number(maxReassignKib),
      auto_speed_up: autoSpeedUp,
    });
    savingDownload = false;
    if (!result.success) {
      downloadError = result.message || 'Failed to save download configuration';
      return;
    }
    downloadPath = downloadPath.trim();
    savedDownloadPath = downloadPath;
    savedConcurrency = concurrency;
    savedSegments = segmentsPerFile;
    savedReassign = maxReassignKib;
    savedAutoSpeedUp = autoSpeedUp;
    downloadMessage = result.message || 'Download configuration saved.';
  }
</script>

<article class="bento-card bento-download" aria-labelledby="download-engine-title">
  <div class="bento-head cyan-accent">
    <span class="material-icons" aria-hidden="true">speed</span>
    <h2 id="download-engine-title">DOWNLOAD ENGINE</h2>
  </div>
  <div class="card-banner cyan-banner">
    <div class="banner-dots"></div>
    <div class="banner-logo-ring download-logo">
      <img src="/images/flasharr_logo.png" alt="Flasharr" />
    </div>
  </div>
  <div class="bento-body dl-body">
    <div class="dl-section">
      <label class="dl-path-field" for="b-dl-path"
        ><span class="dl-path-label"
          ><span class="material-icons" aria-hidden="true">folder_open</span>PATH</span
        ><input
          id="b-dl-path"
          class="dl-path-input"
          bind:value={downloadPath}
          placeholder="/media/downloads"
          aria-invalid={!!downloadError}
        /></label
      >
    </div>
    <div class="dl-section dl-section--conc dl-section--sep">
      <div class="dl-conc-hud">
        <span class="dl-conc-label">CONCURRENCY</span>
        <div
          class="dl-dot-slider"
          role="slider"
          aria-label="Concurrent downloads"
          aria-valuemin="1"
          aria-valuemax="10"
          aria-valuenow={concurrency}
          tabindex="0"
          style={`--pct:${(concurrency - 1) / 9}`}
          onpointerdown={handleSliderPointerDown}
          onpointermove={handleSliderPointerMove}
          onpointerup={handleSliderPointerUp}
          onpointercancel={handleSliderPointerUp}
          onkeydown={handleSliderKeydown}
        >
          <div class="dl-dots" aria-hidden="true">
            {#each Array.from({ length: 10 }, (_, i) => i) as index (index)}<span
                class="dl-dot"
                class:lit={index < concurrency}
                class:hidden={index === concurrency - 1}
                style={`left:calc(${index / 9} * (100% - 40px) + 16px)`}
              ></span>{/each}
          </div>
          <span class="dl-thumb-orb" aria-hidden="true">{concurrency}</span>
        </div>
      </div>
    </div>
    <div class="dl-section dl-section--conc dl-section--sep">
      <label class="dl-path-field" for="b-dl-segments"
        ><span class="dl-path-label">CONNECTIONS PER FILE</span
        ><input
          id="b-dl-segments"
          class="dl-path-input"
          type="number"
          min="1"
          max="16"
          bind:value={segmentsPerFile}
          aria-invalid={!!downloadError}
        /></label
      >
      <label class="dl-path-field" for="b-dl-reassign"
        ><span class="dl-path-label">REASSIGN FLOOR (KiB)</span
        ><input
          id="b-dl-reassign"
          class="dl-path-input"
          type="number"
          min="64"
          max="65536"
          bind:value={maxReassignKib}
          aria-invalid={!!downloadError}
        /></label
      >
      <label class="dl-path-field" for="b-dl-autospeed"
        ><span class="dl-path-label">AUTO SPEED UP (DEFERRED)</span
        ><input id="b-dl-autospeed" type="checkbox" bind:checked={autoSpeedUp} /></label
      >
    </div>
    {#if downloadError}
      <p class="settings-result error" role="alert">{downloadError}</p>
    {:else if downloadMessage}
      <p class="settings-result success" role="status">{downloadMessage}</p>
    {/if}
    <div class="compact-actions">
      <Button
        accent="#00f3ff"
        icon="save"
        width="100%"
        loading={savingDownload}
        disabled={savingDownload ||
          (downloadPath === savedDownloadPath &&
            concurrency === savedConcurrency &&
            segmentsPerFile === savedSegments &&
            maxReassignKib === savedReassign &&
            autoSpeedUp === savedAutoSpeedUp)}
        onclick={saveDownloadConfig}>APPLY</Button
      >
    </div>
  </div>
</article>
<article class="settings-card config-card">
  <div>
    <p class="eyebrow">BITTORRENT</p>
    <h2>qBittorrent</h2>
    <p>Instances, transfer state, and torrent actions live on the dedicated Torrents surface.</p>
  </div>
  <div class="managed">
    <span class="material-icons">downloading</span>
    <div>
      <b>Server managed clients</b><small>Connection credentials stay outside this browser.</small>
    </div>
  </div>
  <div class="card-actions">
    <a class="primary-link" href={resolve('/torrents')}>Open Torrents</a>
  </div>
</article>

<style>
  .bento-download {
    --card-accent: rgba(0, 243, 255, 0.5);
  }
  .bento-download .bento-head h2 {
    flex: 1;
    margin: 0;
    color: #fff;
    font-size: 0.75rem;
    font-weight: 800;
    letter-spacing: 0.12em;
  }
  .cyan-accent {
    border-left-color: #00f3ff8c;
  }
  .cyan-banner {
    background: linear-gradient(135deg, #00f3ff26, #00648c0f 50%, #0a0a0f80);
  }
  .download-logo img {
    filter: drop-shadow(0 0 10px rgba(0, 243, 255, 0.7))
      drop-shadow(0 0 20px rgba(0, 243, 255, 0.3));
  }
  .dl-body {
    gap: 0;
    padding: 0;
  }
  .dl-section {
    padding: 0.85rem;
  }
  .dl-section--sep {
    border-top: 1px solid rgba(255, 255, 255, 0.05);
  }
  .dl-section--conc {
    display: flex;
    flex: 1;
    flex-direction: column;
  }
  .dl-path-field,
  .dl-conc-hud {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  .dl-path-label,
  .dl-conc-label {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    color: var(--cui-text-tertiary);
    font: 700 0.68rem/1 var(--cui-font-mono, monospace);
    letter-spacing: 0.12em;
  }
  .dl-path-label .material-icons {
    color: var(--cui-primary);
    font-size: 1rem;
  }
  .dl-path-input {
    width: 100%;
    box-sizing: border-box;
    padding: 0.65rem;
    border: 1px solid color-mix(in srgb, var(--cui-primary) 18%, transparent);
    border-radius: 8px;
    outline: none;
    background: color-mix(in srgb, var(--cui-primary) 3%, transparent);
    color: var(--cui-text-primary);
    font: 0.82rem var(--cui-font-mono, monospace);
  }
  .dl-path-input:focus-visible {
    border-color: color-mix(in srgb, var(--cui-primary) 55%, transparent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cui-primary) 12%, transparent);
  }
  .dl-dot-slider {
    position: relative;
    display: flex;
    align-items: center;
    height: 48px;
    cursor: col-resize;
    touch-action: none;
    outline: none;
    user-select: none;
  }
  .dl-dot-slider:focus-visible {
    outline: 2px solid var(--cui-primary);
    outline-offset: 2px;
    border-radius: 24px;
  }
  .dl-dot-slider:before {
    content: '';
    position: absolute;
    right: 22px;
    left: 22px;
    top: 50%;
    height: 2px;
    border-radius: 2px;
    background: linear-gradient(
      to right,
      #00f3ff80 0% calc(var(--pct) * 100%),
      #ffffff14 calc(var(--pct) * 100%)
    );
    transform: translateY(-50%);
  }
  .dl-dots {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .dl-dot {
    position: absolute;
    top: 50%;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #ffffff1f;
    transform: translateY(-50%);
  }
  .dl-dot.lit {
    background: var(--cui-primary);
    box-shadow: 0 0 9px color-mix(in srgb, var(--cui-primary) 75%, transparent);
  }
  .dl-dot.hidden {
    opacity: 0;
  }
  .dl-thumb-orb {
    position: absolute;
    z-index: 1;
    top: 50%;
    left: calc(var(--pct) * (100% - 40px));
    display: grid;
    width: 40px;
    height: 40px;
    place-items: center;
    border: 2px solid var(--cui-primary);
    border-radius: 50%;
    background: radial-gradient(circle at 38% 32%, #b4ffff38, #00507814);
    box-shadow: 0 0 16px color-mix(in srgb, var(--cui-primary) 35%, transparent);
    color: var(--cui-primary);
    font: 900 1rem var(--cui-font-mono, monospace);
    transform: translateY(-50%);
    pointer-events: none;
  }
  :global(.settings-panel) .dl-body > .settings-result {
    padding: 0 0.85rem;
  }
  :global(.settings-panel) .dl-body > .compact-actions {
    padding: 0.4rem 0.85rem 0.85rem;
  }
  :global(.settings-panel) .dl-body > .compact-actions :global(.flasharr-btn) {
    min-height: 44px;
  }
  .settings-result {
    margin: 0;
    font-size: var(--cui-text-xs);
    color: var(--cui-text-secondary);
  }
  .settings-result.success {
    color: var(--cui-success);
  }
  .settings-result.error {
    color: var(--cui-danger);
  }
  .config-card {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    overflow: hidden;
  }
  .card-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: auto;
  }
  .primary-link {
    align-self: flex-start;
    padding: 0.65rem 0.9rem;
    border-radius: 0.55rem;
    background: var(--cui-primary, #22d3ee);
    color: #041014;
    font: 800 0.7rem var(--cui-font-mono, monospace);
    text-decoration: none;
    text-transform: uppercase;
  }
  .eyebrow {
    margin: 0 0 0.45rem;
    color: var(--cui-primary, #22d3ee);
    font: 700 0.68rem/1 var(--cui-font-mono, monospace);
    letter-spacing: 0.14em;
  }
  .settings-card h2 {
    margin: 0 0 0.45rem;
    font-size: 1.05rem;
  }
  .settings-card p {
    color: var(--cui-text-secondary, #91a0ae);
    font-size: 0.82rem;
    line-height: 1.5;
  }
  .managed {
    margin-top: 1.25rem;
    display: flex;
    gap: 0.7rem;
    align-items: center;
    padding: 0.8rem;
    border-radius: 0.7rem;
    background: #ffffff09;
  }
  .managed small {
    display: block;
    color: var(--cui-text-tertiary, #71808e);
    font: 600 0.64rem/1.5 var(--cui-font-mono, monospace);
  }
  .compact-actions {
    display: flex;
    gap: 0.4rem;
    margin-top: auto;
    padding-top: 0.6rem;
  }
  .compact-actions :global(.flasharr-btn) {
    height: 44px;
    min-height: 44px;
    box-sizing: border-box;
  }
  @media (prefers-reduced-motion: reduce) {
    .dl-dot,
    .dl-thumb-orb {
      transition: none;
    }
  }
</style>
