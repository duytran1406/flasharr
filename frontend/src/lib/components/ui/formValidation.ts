// Lucian UX/UI Prompt #244 · MIT License (c) 2026 Seokwoooo · https://lucianlabs.dev/uxui-prompt/#244

export interface ValidationSummaryItem {
  key: string;
  fieldId: string;
  label: string;
  message: string;
  fixed: boolean;
}

export function prefersReducedMotion(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return false;
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export function scrollAndFocusField(fieldId: string): void {
  if (typeof document === 'undefined') return;
  const el = document.getElementById(fieldId);
  if (!(el instanceof HTMLElement)) return;
  const rm = prefersReducedMotion();
  try {
    el.scrollIntoView({ behavior: rm ? 'auto' : 'smooth', block: 'center' });
  } catch {
    el.scrollIntoView();
  }
  try {
    el.focus({ preventScroll: true });
  } catch {
    el.focus();
  }
}

export function triggerShakeFields(
  keys: string[],
  setShake: (next: string[]) => void,
): () => void {
  if (keys.length === 0 || prefersReducedMotion()) {
    setShake([]);
    return () => {};
  }
  setShake([]);
  let clearTimer: ReturnType<typeof setTimeout> | null = null;
  const raf =
    typeof requestAnimationFrame === 'function'
      ? requestAnimationFrame(() => {
          setShake([...keys]);
          clearTimer = setTimeout(() => setShake([]), 420);
        })
      : 0;
  if (!raf) {
    setShake([...keys]);
    clearTimer = setTimeout(() => setShake([]), 420);
  }
  return () => {
    if (raf && typeof cancelAnimationFrame === 'function') cancelAnimationFrame(raf);
    if (clearTimer) clearTimeout(clearTimer);
  };
}
