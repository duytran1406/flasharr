<!-- Lucian UX/UI Prompt #269 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#269 -->
<script lang="ts" module>
  export interface ConfirmOption {
    id: string;
    label: string;
    description?: string;
    checked: boolean;
  }
</script>

<script lang="ts">
  import Modal from './Modal.svelte';
  import Button from './Button.svelte';
  import Checkbox from './Checkbox.svelte';

  interface Props {
    open: boolean;
    onClose: () => void;
    onConfirm: (options: Record<string, boolean>) => void | Promise<void>;
    title: string;
    description?: string;
    tone?: 'danger' | 'warning' | 'primary';
    confirmLabel?: string;
    cancelLabel?: string;
    /** When provided, user must type this exact text to enable confirmation (#269). */
    confirmText?: string;
    /** Optional checkboxes (e.g. delete files from disk, add import exclusion). */
    options?: ConfirmOption[];
    /** Fired when any option checkbox changes. */
    onOptionChange?: (id: string, checked: boolean) => void;
    loading?: boolean;
    error?: string | null;
  }

  let {
    open,
    onClose,
    onConfirm,
    title,
    description,
    tone = 'danger',
    confirmLabel = 'Confirm',
    cancelLabel = 'Cancel',
    confirmText,
    options = [],
    onOptionChange,
    loading = false,
    error = null,
  }: Props = $props();

  let typed = $state('');
  let optionState = $state<Record<string, boolean>>({});

  $effect(() => {
    if (open) {
      typed = '';
      const next: Record<string, boolean> = {};
      for (const opt of options) next[opt.id] = opt.checked;
      optionState = next;
    }
  });

  const needsMatch = $derived(Boolean(confirmText && confirmText.trim().length > 0));
  const matches = $derived(!needsMatch || typed.trim() === confirmText!.trim());
  const accentColor = $derived(
    tone === 'danger'
      ? 'var(--cui-danger)'
      : tone === 'warning'
        ? 'var(--cui-warning)'
        : 'var(--cui-primary)',
  );
  const confirmVariant = $derived(tone === 'danger' ? 'danger' : 'primary');

  async function submit() {
    if (!matches || loading) return;
    await onConfirm({ ...optionState });
  }
</script>

<Modal {open} {onClose} size="sm" {title} accent={accentColor}>
  <div class="cui-confirm">
    {#if description}
      <p class="cui-confirm-desc">{description}</p>
    {/if}

    {#if options.length > 0}
      <div class="cui-confirm-options">
        {#each options as opt (opt.id)}
          <Checkbox
            bind:checked={optionState[opt.id]}
            label={opt.label}
            description={opt.description}
            disabled={loading}
            onChange={(checked) => onOptionChange?.(opt.id, checked)}
          />
        {/each}
      </div>
    {/if}

    {#if needsMatch}
      <label class="cui-confirm-match">
        <span class="cui-confirm-match-label">
          Type <strong>{confirmText}</strong> to confirm
        </span>
        <input
          type="text"
          class="cui-field"
          bind:value={typed}
          placeholder={confirmText}
          autocomplete="off"
          disabled={loading}
        />
      </label>
    {/if}

    {#if error}
      <div class="cui-confirm-error" role="alert">{error}</div>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="ghost" onClick={onClose} disabled={loading}>{cancelLabel}</Button>
    <Button
      variant={confirmVariant}
      accent={accentColor}
      {loading}
      disabled={!matches || loading}
      onClick={submit}
    >
      {confirmLabel}
    </Button>
  {/snippet}
</Modal>

<style>
  .cui-confirm {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-md);
  }
  .cui-confirm-desc {
    margin: 0;
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-sm);
    line-height: 1.5;
  }
  .cui-confirm-options {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-sm);
    padding-top: var(--cui-space-xs);
    border-top: 1px solid var(--cui-line);
  }
  .cui-confirm-match {
    display: flex;
    flex-direction: column;
    gap: var(--cui-space-xs);
  }
  .cui-confirm-match-label {
    color: var(--cui-text-secondary);
    font-size: var(--cui-text-xs);
  }
  .cui-confirm-match-label strong {
    color: var(--cui-text-primary);
    font-family: var(--cui-font-mono);
  }
  .cui-confirm-error {
    padding: var(--cui-space-xs) var(--cui-space-sm);
    border: 1px solid var(--cui-tone-danger-border);
    border-radius: var(--cui-radius-tag);
    background: var(--cui-tone-danger-bg);
    color: var(--cui-tone-danger-fg);
    font-size: var(--cui-text-xs);
  }
</style>
