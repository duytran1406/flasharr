import type { ReleaseVerdictDto } from '$lib/api/generated/ReleaseVerdictDto';
import {
  QUALITY_RUNG_CATALOG,
  resolveCanonicalRungId,
} from '$lib/components/arr/arrOpsHelpers';

const DISALLOWED_QUALITY_RE = /^Quality\s+(.+?)\s+not allowed by profile$/i;

/**
 * Extracts the canonical quality rung ID when a release verdict was rejected
 * specifically because its quality is not enabled in the active Quality Profile.
 */
export function extractDisallowedQualityRung(
  verdict?: ReleaseVerdictDto | null,
): string | null {
  if (!verdict || verdict.accepted) return null;
  for (const rawReason of verdict.rejection_reasons ?? []) {
    const match = rawReason.trim().match(DISALLOWED_QUALITY_RE);
    if (!match?.[1]) continue;
    const rawRung = match[1].trim();
    return (
      resolveCanonicalRungId(rawRung) ??
      resolveCanonicalRungId(verdict.quality_rung ?? '') ??
      rawRung
    );
  }
  return null;
}

/**
 * Inserts `rungId` into a Quality Profile's `items` array while preserving any
 * `@cutoff:` / `@upgrade:` / `@cf:` metadata tokens and keeping rungs ordered
 * along the canonical quality ladder.
 */
export function addQualityRungToProfileItems(
  existingItems: readonly string[],
  rungId: string,
): { items: string[]; changed: boolean } {
  const canonicalTarget = resolveCanonicalRungId(rungId) ?? rungId.trim();
  if (!canonicalTarget) {
    return { items: [...existingItems], changed: false };
  }

  const metaItems: string[] = [];
  const rungItems: string[] = [];
  const seenRungs = new Set<string>();

  for (const raw of existingItems) {
    const trimmed = raw.trim();
    if (!trimmed) continue;
    if (trimmed.startsWith('@')) {
      metaItems.push(trimmed);
      continue;
    }
    const canonical = resolveCanonicalRungId(trimmed) ?? trimmed;
    if (!seenRungs.has(canonical)) {
      seenRungs.add(canonical);
      rungItems.push(canonical);
    }
  }

  if (seenRungs.has(canonicalTarget)) {
    return { items: [...existingItems], changed: false };
  }

  rungItems.push(canonicalTarget);

  const catalogOrder = new Map(QUALITY_RUNG_CATALOG.map((def, idx) => [def.id, idx]));
  const known = rungItems
    .filter((id) => catalogOrder.has(id))
    .sort((a, b) => (catalogOrder.get(a) ?? 0) - (catalogOrder.get(b) ?? 0));
  const unknown = rungItems.filter((id) => !catalogOrder.has(id));

  return {
    items: [...metaItems, ...known, ...unknown],
    changed: true,
  };
}
