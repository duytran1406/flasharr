/**
 * Shared modal stack coordinator so nested modals (max depth 2) route Escape
 * and backdrop dismissal ONLY to the topmost open dialog and keep background
 * modal state predictable.
 */
const openStack: symbol[] = [];

export function pushModal(id: symbol): number {
  const existing = openStack.indexOf(id);
  if (existing !== -1) return existing;
  openStack.push(id);
  return openStack.length - 1;
}

export function popModal(id: symbol): void {
  const idx = openStack.indexOf(id);
  if (idx !== -1) openStack.splice(idx, 1);
}

export function isTopModal(id: symbol): boolean {
  return openStack.length > 0 && openStack[openStack.length - 1] === id;
}

export function modalDepth(): number {
  return openStack.length;
}

const listeners = new Set<() => void>();

export function onModalTopLayer(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function notifyModalTopLayer(): void {
  for (const listener of listeners) listener();
}
