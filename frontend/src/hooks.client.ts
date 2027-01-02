import type { HandleClientError } from '@sveltejs/kit';

const STALE_CHUNK_RELOAD_KEY = 'flasharr_chunk_reload_at';
const RELOAD_COOLDOWN_MS = 15_000;

const STALE_CHUNK_PATTERNS = [
  'Failed to fetch dynamically imported module',
  'Importing a module script failed',
  'error loading dynamically imported module',
  'Expected a JavaScript-or-Wasm module script',
  'Expected a JavaScript module script',
];

export function isStaleChunkError(error: unknown): boolean {
  const message =
    error instanceof Error
      ? `${error.name}: ${error.message}`
      : typeof error === 'string'
        ? error
        : typeof error === 'object' && error !== null && 'message' in error
          ? String((error as { message?: unknown }).message ?? '')
          : '';
  if (!message) return false;
  return STALE_CHUNK_PATTERNS.some((pattern) => message.includes(pattern));
}

export function recoverFromStaleChunk(): boolean {
  if (typeof window === 'undefined') return false;
  const now = Date.now();
  try {
    const raw = window.sessionStorage.getItem(STALE_CHUNK_RELOAD_KEY);
    const lastAttempt = raw ? Number(raw) : 0;
    if (Number.isFinite(lastAttempt) && lastAttempt > 0 && now - lastAttempt < RELOAD_COOLDOWN_MS) {
      return false;
    }
    window.sessionStorage.setItem(STALE_CHUNK_RELOAD_KEY, String(now));
  } catch {
    // sessionStorage unavailable (e.g. restricted browsing mode); still attempt one reload.
  }
  window.location.reload();
  return true;
}

if (typeof window !== 'undefined') {
  window.addEventListener('vite:preloadError', (event) => {
    event.preventDefault();
    recoverFromStaleChunk();
  });
}

export const handleError: HandleClientError = ({ error }) => {
  if (isStaleChunkError(error)) {
    recoverFromStaleChunk();
    return { message: 'A new version of Flasharr is available. Reloading…' };
  }
  return { message: 'Something went wrong' };
};
