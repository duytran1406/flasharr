/**
 * Regression guard for Cyber-Dark Elite CSS tokens (DESIGN.md & KR1.4):
 * 1. Prevents broken regex-tokenized 8-digit hex-alpha concatenations such as
 *    `var(--cui-primary) 08` or `var(--cui-primary)cc` (browsers drop these
 *    invalid declarations; tinted tokens must use `color-mix(in srgb, ...)`).
 * 2. Enforces the Flasharr Obsidian dark-only contract: zero light rules.
 * 3. Blocks banned rgba(0, 243, 255, ...), --ux-* inside core-ui/ (outside
 *    tokens.css bridge), and border-left danger/error accent bars.
 */
import { describe, expect, it } from 'vitest';

const CORE_UI_STYLE_FILES = import.meta.glob<string>(
  [
    '../../../../core-ui/styles/**/*.css',
    '../../../../core-ui/styles/**/*.svelte',
    '../../../../core-ui/src/**/*.css',
    '../../../../core-ui/src/**/*.svelte',
  ],
  { query: '?raw', import: 'default', eager: true },
);

const FRONTEND_STYLE_FILES = import.meta.glob<string>(['../../**/*.css', '../../**/*.svelte'], {
  query: '?raw',
  import: 'default',
  eager: true,
});

/**
 * Matches `var(--token) XX` or `var(--token)XX` where `XX` is a 2-digit hex
 * alpha byte. Negative lookahead `(?![%.])` excludes valid CSS percentages
 * (e.g. `color-mix(in srgb, var(--cui-primary) 30%, transparent)` or
 * `var(--glow-color) 25%`) where `%` or `.` creates a `\b` boundary.
 */
const INVALID_VAR_HEX_ALPHA_RE = /var\(--[a-zA-Z0-9-]+\)\s*[0-9a-fA-F]{2}\b(?![%.])/g;

const LIGHT_COLOR_SCHEME_RE = /@media[^{]*\(\s*prefers-color-scheme\s*:\s*light\s*\)/gi;
const LIGHT_DATA_THEME_RE = /\[data-theme\s*=\s*['"]?light['"]?\]/gi;

export function findInvalidVarHexAlpha(content: string): Array<{ line: number; match: string }> {
  const hits: Array<{ line: number; match: string }> = [];
  const lines = content.split('\n');
  for (let i = 0; i < lines.length; i += 1) {
    for (const match of lines[i].matchAll(INVALID_VAR_HEX_ALPHA_RE)) {
      hits.push({ line: i + 1, match: match[0] });
    }
  }
  return hits;
}

export function findLightThemeRules(content: string): Array<{ line: number; match: string }> {
  const hits: Array<{ line: number; match: string }> = [];
  const lines = content.split('\n');
  for (let i = 0; i < lines.length; i += 1) {
    for (const match of lines[i].matchAll(LIGHT_COLOR_SCHEME_RE)) {
      hits.push({ line: i + 1, match: match[0] });
    }
    for (const match of lines[i].matchAll(LIGHT_DATA_THEME_RE)) {
      hits.push({ line: i + 1, match: match[0] });
    }
  }
  return hits;
}

const BANNED_RGBA_CYAN_RE = /rgba\(\s*0\s*,\s*243\s*,\s*255\b/gi;
const CORE_UI_UX_TOKEN_RE = /var\(--ux-[a-zA-Z0-9-]+\)/g;
const BORDER_LEFT_DANGER_RE = /border-left(?:-color)?\s*:\s*[^;]*(?:--cui-danger|#ef\d)/gi;

export function findRegexHits(content: string, re: RegExp): Array<{ line: number; match: string }> {
  const hits: Array<{ line: number; match: string }> = [];
  const lines = content.split('\n');
  for (let i = 0; i < lines.length; i += 1) {
    for (const match of lines[i].matchAll(re)) {
      hits.push({ line: i + 1, match: match[0] });
    }
  }
  return hits;
}

describe('Cyber-Dark Elite CSS token hygiene', () => {
  const allFiles: Array<[string, string]> = [
    ...Object.entries(CORE_UI_STYLE_FILES),
    ...Object.entries(FRONTEND_STYLE_FILES),
  ];

  it('discovers CSS and Svelte files in ../core-ui/styles and src/', () => {
    const corePaths = Object.keys(CORE_UI_STYLE_FILES);
    const frontendPaths = Object.keys(FRONTEND_STYLE_FILES);

    expect(corePaths.some((p) => p.endsWith('/core-ui/styles/primitives.css'))).toBe(true);
    expect(corePaths.some((p) => p.endsWith('/core-ui/styles/glass.css'))).toBe(true);
    expect(corePaths.some((p) => p.endsWith('/core-ui/styles/media-card.css'))).toBe(true);
    expect(corePaths.some((p) => p.endsWith('/core-ui/styles/tokens.css'))).toBe(true);
    expect(
      frontendPaths.some((p) => p.endsWith('/components/downloads/add/AddDownloadModal.svelte')),
    ).toBe(true);
    expect(
      frontendPaths.some((p) => p.endsWith('/components/downloads/ProviderGrabModal.svelte')),
    ).toBe(true);
    expect(
      frontendPaths.some((p) => p.endsWith('/components/downloads/ReleaseDetailModal.svelte')),
    ).toBe(true);
    expect(frontendPaths.length).toBeGreaterThan(20);
  });

  it('has zero broken var(--*) <hexAlpha> CSS declarations across core-ui and frontend', () => {
    const violations: string[] = [];

    for (const [filePath, content] of allFiles) {
      for (const hit of findInvalidVarHexAlpha(content)) {
        violations.push(`${filePath}:${hit.line} -> ${hit.match}`);
      }
    }

    expect(violations).toEqual([]);
  });

  it('keeps dark-only styling across all core-ui and frontend files', () => {
    const violations: string[] = [];

    for (const [filePath, content] of allFiles) {
      for (const hit of findLightThemeRules(content)) {
        violations.push(`${filePath}:${hit.line} -> ${hit.match}`);
      }
    }

    expect(violations).toEqual([]);
  });

  it('blocks rgba(0,243,255), --ux-* inside core-ui/, and border-left danger accent bars', () => {
    const cyanHits: string[] = [];
    const uxInCoreHits: string[] = [];
    const borderLeftHits: string[] = [];

    for (const [filePath, content] of allFiles) {
      for (const hit of findRegexHits(content, BANNED_RGBA_CYAN_RE)) {
        cyanHits.push(`${filePath}:${hit.line} -> ${hit.match}`);
      }
      if (filePath.includes('/core-ui/') && !filePath.endsWith('/core-ui/styles/tokens.css')) {
        for (const hit of findRegexHits(content, CORE_UI_UX_TOKEN_RE)) {
          uxInCoreHits.push(`${filePath}:${hit.line} -> ${hit.match}`);
        }
      }
      for (const hit of findRegexHits(content, BORDER_LEFT_DANGER_RE)) {
        borderLeftHits.push(`${filePath}:${hit.line} -> ${hit.match}`);
      }
    }

    expect(cyanHits).toEqual([]);
    expect(uxInCoreHits).toEqual([]);
    expect(borderLeftHits).toEqual([]);
  });

  it('detector catches space-separated and concatenated hex-alpha suffixes while allowing color-mix percentages', () => {
    const brokenSamples = [
      '--glow-tint: var(--cui-primary) 05;',
      'background-image: radial-gradient(var(--cui-primary) 08 1px, #0000 1px);',
      'border-color: var(--cui-primary) 4d !important;',
      'box-shadow: 0 0 8px var(--cui-primary) 1a !important;',
      'box-shadow: 8px 0 28px var(--cui-primary) 59;',
      'filter: drop-shadow(0 0 8px var(--cui-primary) cc);',
      'background: var(--cui-primary) 0d;',
      'background: var(--cui-primary) 0a;',
      'background: var(--cui-primary) 1f;',
      'background: var(--cui-primary)08;',
    ];

    for (const sample of brokenSamples) {
      expect(findInvalidVarHexAlpha(sample).length, `expected hit for: ${sample}`).toBe(1);
    }

    const validSamples = [
      '--glow-tint: color-mix(in srgb, var(--cui-primary) 2%, transparent);',
      'border-color: color-mix(in srgb, var(--cui-primary) 30%, transparent) !important;',
      'filter: drop-shadow(0 0 8px color-mix(in srgb, var(--cui-primary) 80%, transparent));',
      'background: linear-gradient(90deg, transparent 0%, var(--glow-color) 25%, transparent 100%);',
      'background: linear-gradient(90deg, transparent 0%, var(--glow-color) 12.5%, transparent 100%);',
      'padding: var(--cui-space-sm) 12px;',
    ];

    for (const sample of validSamples) {
      expect(findInvalidVarHexAlpha(sample), `expected clean for: ${sample}`).toEqual([]);
    }

    expect(
      findLightThemeRules('@media (prefers-color-scheme: light) { body { color: #000; } }'),
    ).toHaveLength(1);
    expect(findLightThemeRules('[data-theme="light"] { --cui-surface-0: #fff; }')).toHaveLength(1);
    expect(
      findLightThemeRules('@media (prefers-reduced-motion: reduce) { * { animation: none; } }'),
    ).toEqual([]);
  });
});
