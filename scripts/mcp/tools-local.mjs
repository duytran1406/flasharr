/**
 * Offline-Capable Local Repository Vibecoding & Guardrail Tools for Flasharr.
 *
 * Dynamically inspects the checked-out Flasharr workspace (`backend/`, `frontend/`,
 * `core-ui/`, `scripts/`, `docs/`) without requiring a running Flasharr server,
 * plus optional live HTTP SPA shell verification in `flasharr_ui_probe`.
 */

import { execFile, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';

const execFileAsync = promisify(execFile);

const ALLOWED_CRATES = new Set([
  'flasharr-core',
  'flasharr-store',
  'flasharr-engine',
  'flasharr-providers',
  'flasharr-server',
]);

const ALLOWED_CHECKS = [
  'architecture',
  'ts_bindings',
  'frontend_check',
  'frontend_lint',
  'cargo_check',
];

const FALLBACK_PUBLIC_ROUTES = new Set([
  'GET /api/health',
  'GET /api/capabilities',
  'POST /api/auth/login',
  'GET /api/setup/status',
  'POST /api/setup',
]);

// Canonical Cyber-Dark Elite CSS hygiene regexes matching `frontend/src/lib/__tests__/cssTokens.test.ts`.
const INVALID_VAR_HEX_ALPHA_RE = /var\(--[a-zA-Z0-9_-]+\)\s*[0-9a-fA-F]{2}\b(?![%.])/g;
const LIGHT_COLOR_SCHEME_RE = /@media[^{]*\(\s*prefers-color-scheme\s*:\s*light\s*\)/gi;
const LIGHT_DATA_THEME_RE = /\[data-theme\s*=\s*['"]?light['"]?\]/gi;

// eslint-disable-next-line no-control-regex
const ANSI_ESCAPE_RE = /\x1B(?:[@-Z\\-_]|\[[0-?]*[ -/]*[@-~])/g;

export function stripAnsi(text) {
  return String(text ?? '').replace(ANSI_ESCAPE_RE, '');
}

function jsonToolResult(payload, isError = false) {
  return {
    content: [
      {
        type: 'text',
        text: typeof payload === 'string' ? payload : JSON.stringify(payload, null, 2),
      },
    ],
    ...(isError ? { isError: true } : {}),
  };
}

function clampInt(val, fallback, min, max) {
  if (val === undefined || val === null || val === '') return fallback;
  const n = Number(val);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, Math.trunc(n)));
}

function isInsideDir(parentDir, targetPath) {
  const resolvedParent = path.resolve(parentDir);
  const resolvedTarget = path.resolve(targetPath);
  return (
    resolvedTarget === resolvedParent ||
    resolvedTarget.startsWith(`${resolvedParent}${path.sep}`)
  );
}

function walkFiles(rootDir, predicate, out = []) {
  if (!fs.existsSync(rootDir)) return out;
  const entries = fs.readdirSync(rootDir, { withFileTypes: true });
  for (const entry of entries) {
    if (entry.name === 'node_modules' || entry.name === 'target' || entry.name.startsWith('.')) {
      continue;
    }
    const full = path.join(rootDir, entry.name);
    if (entry.isDirectory()) {
      walkFiles(full, predicate, out);
    } else if (entry.isFile() && predicate(full, entry.name)) {
      out.push(full);
    }
  }
  return out;
}

/**
 * Builds a child-process environment with standard toolchain directories included in `PATH`
 * (covers non-interactive GUI MCP hosts where `~/.bashrc` / `mise` / `rustup` are absent)
 * and ANSI colors disabled for clean JSON diagnostics.
 */
function buildToolEnv(baseEnv = process.env) {
  const home = baseEnv.HOME || os.homedir() || '';
  const extraDirs = [
    path.dirname(process.execPath),
    home ? path.join(home, '.local/share/mise/shims') : '',
    home ? path.join(home, '.cargo/bin') : '',
    '/home/linuxbrew/.linuxbrew/opt/rustup/bin',
    '/home/linuxbrew/.linuxbrew/bin',
    '/usr/local/bin',
    '/usr/bin',
    '/bin',
  ].filter((d) => d && fs.existsSync(d));

  const currentParts = String(baseEnv.PATH || '')
    .split(path.delimiter)
    .filter(Boolean);
  const seen = new Set(currentParts);
  const mergedPath = [...currentParts];
  for (const dir of extraDirs) {
    if (!seen.has(dir)) {
      seen.add(dir);
      mergedPath.push(dir);
    }
  }

  return {
    ...baseEnv,
    PATH: mergedPath.join(path.delimiter),
    NO_COLOR: '1',
    FORCE_COLOR: '0',
    CARGO_TERM_COLOR: 'never',
  };
}

/**
 * Parses `PUBLIC_ROUTES` from `backend/crates/server/src/http/auth_layer.rs` with fallback.
 */
function loadPublicRoutes(repoRoot) {
  const authLayerPath = path.join(
    repoRoot,
    'backend/crates/server/src/http/auth_layer.rs',
  );
  if (!fs.existsSync(authLayerPath)) {
    return FALLBACK_PUBLIC_ROUTES;
  }
  const src = fs.readFileSync(authLayerPath, 'utf8');
  const blockMatch = src.match(/pub\s+const\s+PUBLIC_ROUTES[\s\S]*?=\s*&\[([\s\S]*?)\];/);
  if (!blockMatch) {
    return FALLBACK_PUBLIC_ROUTES;
  }
  const found = new Set();
  const itemRe = /\(\s*Verb::(Get|Post|Put|Patch|Delete)\s*,\s*"([^"]+)"\s*\)/g;
  let m;
  while ((m = itemRe.exec(blockMatch[1])) !== null) {
    found.add(`${m[1].toUpperCase()} ${m[2]}`);
  }
  return found.size > 0 ? found : FALLBACK_PUBLIC_ROUTES;
}

/**
 * Extracts all production HTTP routes from `backend/crates/server/src/http/routes/mod.rs`.
 */
export function parseBackendRoutes(repoRoot) {
  const routesFile = path.join(
    repoRoot,
    'backend/crates/server/src/http/routes/mod.rs',
  );
  if (!fs.existsSync(routesFile)) {
    return [];
  }
  const publicRoutes = loadPublicRoutes(repoRoot);
  const fullSrc = fs.readFileSync(routesFile, 'utf8');
  // Exclude inline `#[cfg(test)] mod ... {` blocks at the bottom of `routes/mod.rs`
  // (without tripping on `#[cfg(test)] mod auth_tests;` declaration near line 8).
  const inlineTestModMatch = fullSrc.match(
    /\n#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+[A-Za-z0-9_]+\s*\{/,
  );
  const prodSrc = inlineTestModMatch
    ? fullSrc.slice(0, inlineTestModMatch.index)
    : fullSrc;

  const regex =
    /entry\(\s*Verb::(Get|Post|Put|Patch|Delete)\s*,\s*"([^"]+)"\s*,\s*([A-Za-z0-9_:]+)\s*,?\s*\)/g;
  const routes = [];
  let match;
  while ((match = regex.exec(prodSrc)) !== null) {
    const verb = match[1].toUpperCase();
    const routePath = match[2];
    const handler = match[3];
    routes.push({
      verb,
      path: routePath,
      handler,
      auth_required: !publicRoutes.has(`${verb} ${routePath}`),
    });
  }
  return routes;
}

/**
 * Categorizes a `--cui-*` or `--ux-*` CSS custom property name for fast UI vibecoding lookup.
 */
function categorizeCuiToken(name) {
  if (name.startsWith('--ux-')) return 'ux_bridge';
  if (name.startsWith('--cui-score-')) return 'score';
  if (name.startsWith('--cui-surface-')) return 'surface';
  if (
    name.startsWith('--cui-glass') ||
    name.startsWith('--cui-shadow-') ||
    name.startsWith('--cui-glow-')
  ) {
    return 'glass_glow';
  }
  if (name.startsWith('--cui-input-')) return 'input';
  if (name.startsWith('--cui-text-') || name.startsWith('--cui-font-')) return 'typography';
  if (name.startsWith('--cui-space-')) return 'spacing';
  if (name.startsWith('--cui-radius-')) return 'radius';
  if (name.startsWith('--cui-duration-') || name.startsWith('--cui-ease-')) return 'motion';
  if (name.startsWith('--cui-z-')) return 'z_index';
  if (
    name.startsWith('--cui-touch-') ||
    name.startsWith('--cui-mobile-') ||
    name.startsWith('--cui-sidebar-') ||
    name.startsWith('--cui-header-') ||
    name.startsWith('--cui-screen-') ||
    name.startsWith('--cui-row-')
  ) {
    return 'layout_touch';
  }
  return 'brand_semantic';
}

/**
 * Parses `--cui-*` and `--ux-*` design tokens from `core-ui/styles/tokens.css`.
 */
export function parseUiTokens(repoRoot) {
  const tokensPath = path.join(repoRoot, 'core-ui/styles/tokens.css');
  if (!fs.existsSync(tokensPath)) return [];
  const src = fs.readFileSync(tokensPath, 'utf8');
  const rootMatch = src.match(/:root\s*\{([\s\S]*?)\}/);
  const block = rootMatch ? rootMatch[1] : src;

  const tokens = [];
  const lineRegex = /^\s*(--(?:cui|ux)-[a-zA-Z0-9_-]+)\s*:\s*([^;]+);/gm;
  let m;
  while ((m = lineRegex.exec(block)) !== null) {
    tokens.push({
      name: m[1],
      value: m[2].replace(/\s+/g, ' ').trim(),
      category: categorizeCuiToken(m[1]),
    });
  }
  return tokens;
}

/**
 * Loads `<count> <path>` entries from `scripts/frontend-{fetch,size}-allowlist.txt`.
 */
function loadCountAllowlist(filePath) {
  const map = new Map();
  if (!fs.existsSync(filePath)) return map;
  const lines = fs.readFileSync(filePath, 'utf8').split('\n');
  for (const raw of lines) {
    const trimmed = raw.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const m = trimmed.match(/^(\d+)\s+(.+)$/);
    if (m) {
      map.set(m[2].trim(), Number(m[1]));
    }
  }
  return map;
}

/**
 * Extracts CSS segments (`<style>...</style>` and inline `style="..."`) from `.svelte`
 * files, or full file content for `.css` files, so JS `<script>` strings are not linted as CSS.
 */
function extractStyleSegments(src, absFile) {
  if (absFile.endsWith('.css')) {
    return [src];
  }
  if (!absFile.endsWith('.svelte')) {
    return [];
  }
  const segments = [];
  const styleBlockRe = /<style\b[^>]*>([\s\S]*?)<\/style>/gi;
  let m;
  while ((m = styleBlockRe.exec(src)) !== null) {
    segments.push(m[1]);
  }
  const inlineStyleRe = /\bstyle\s*=\s*(?:"([^"]*)"|'([^']*)')/gi;
  while ((m = inlineStyleRe.exec(src)) !== null) {
    segments.push(m[1] ?? m[2] ?? '');
  }
  return segments;
}

/**
 * Strips `/* ... *\/` and `// ...` comments from JS/TS code segments to avoid comment false positives.
 */
function stripCodeComments(code) {
  return code
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/(^|[^:\\])\/\/.*$/gm, '$1');
}

/**
 * Scans a Svelte/TS/CSS file for Flasharr architecture & Cyber-Dark CSS anti-patterns.
 */
export function lintFrontendFile(repoRoot, absFile, allowlists = null) {
  const rel = path.relative(repoRoot, absFile).split(path.sep).join('/');
  if (
    rel.endsWith('.test.ts') ||
    rel.endsWith('.spec.ts') ||
    rel.includes('/__tests__/') ||
    rel.endsWith('.gen.ts')
  ) {
    return [];
  }

  const src = fs.readFileSync(absFile, 'utf8');
  const issues = [];
  const isFrontendSource =
    rel.startsWith('frontend/src/') && (rel.endsWith('.svelte') || rel.endsWith('.ts'));

  // Rule 6 & WebSocket gateway rule on frontend TS / Svelte code
  if (isFrontendSource) {
    const codeText = rel.endsWith('.svelte')
      ? stripCodeComments(src.replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, ''))
      : stripCodeComments(src);

    if (!rel.startsWith('frontend/src/lib/api/')) {
      // Match `check-architecture.sh`'s exact `\bfetch\(` count on raw source when checking allowlist,
      // while avoiding false positives on un-allowlisted comments when raw has 0 or comment-only hits.
      const codeFetchMatches = codeText.match(/\bfetch\(/g);
      const count = codeFetchMatches ? codeFetchMatches.length : 0;
      const allowedCount = allowlists?.fetchAllow?.get(rel) ?? 0;
      if (count > allowedCount) {
        issues.push({
          rule: 'single-fetch-gateway',
          severity: 'error',
          message: `${rel} calls fetch( ${count} time(s); all HTTP calls must go through frontend/src/lib/api/client.ts.`,
        });
      }
    }

    if (rel !== 'frontend/src/lib/api/socket.ts') {
      const wsMatches = codeText.match(/\bnew\s+WebSocket\s*\(/g);
      if (wsMatches && wsMatches.length > 0) {
        issues.push({
          rule: 'single-ws-gateway',
          severity: 'error',
          message: `${rel} opens a raw WebSocket; use realtime() from frontend/src/lib/api/socket.ts.`,
        });
      }
    }

    const lineCount = src.endsWith('\n')
      ? src.split('\n').length - 1
      : src.split('\n').length;
    const maxAllowedLines = allowlists?.sizeAllow?.get(rel) ?? 2000;
    if (lineCount > maxAllowedLines) {
      issues.push({
        rule: 'frontend-max-lines',
        severity: 'warn',
        message: `${rel} is ${lineCount} lines (architecture limit is ${maxAllowedLines} lines).`,
      });
    }
  }

  // Cyber-Dark Elite CSS token hygiene (matches `frontend/src/lib/__tests__/cssTokens.test.ts`):
  // 1) `var(--token) 08` or `var(--token)cc` broken 8-digit hex-alpha concatenations
  //    (excluding valid `color-mix(in srgb, var(--cui-primary) 16%, ...)` percentages via `(?![%.])`).
  // 2) Dark-only theme contract (no `prefers-color-scheme: light` or `[data-theme="light"]`).
  const styleSegments = extractStyleSegments(src, absFile);
  for (const segment of styleSegments) {
    const cleanCss = segment.replace(/\/\*[\s\S]*?\*\//g, '');
    for (const hm of cleanCss.matchAll(INVALID_VAR_HEX_ALPHA_RE)) {
      issues.push({
        rule: 'cui-color-mix-alpha',
        severity: 'error',
        message: `${rel} contains "${hm[0]}" — never concatenate hex alpha onto CSS variables; use color-mix(in srgb, var(--cui-*) N%, transparent).`,
      });
    }
    for (const lm of cleanCss.matchAll(LIGHT_COLOR_SCHEME_RE)) {
      issues.push({
        rule: 'cyber-dark-only-theme',
        severity: 'error',
        message: `${rel} contains "${lm[0]}" — Flasharr uses a strict dark-only Cyber-Dark Elite contract.`,
      });
    }
    for (const dm of cleanCss.matchAll(LIGHT_DATA_THEME_RE)) {
      issues.push({
        rule: 'cyber-dark-only-theme',
        severity: 'error',
        message: `${rel} contains "${dm[0]}" — Flasharr uses a strict dark-only Cyber-Dark Elite contract.`,
      });
    }
  }

  return issues;
}

/**
 * Non-destructively verifies `ts-rs` TypeScript DTO bindings by exporting them into
 * an isolated `TS_RS_EXPORT_DIR` temporary directory (`--lib export_bindings`) and
 * comparing against `frontend/src/lib/api/generated/` without ever deleting or
 * mutating files in the working tree.
 */
async function runNonDestructiveTsBindingsCheck({ repoRoot, timeoutMs, toolEnv }) {
  const generatedDir = path.join(repoRoot, 'frontend/src/lib/api/generated');
  const tmpExportDir = fs.mkdtempSync(path.join(os.tmpdir(), 'flasharr-mcp-tsrs-'));
  const started = Date.now();

  try {
    const { stdout, stderr } = await execFileAsync(
      'cargo',
      [
        'test',
        '--quiet',
        '-p',
        'flasharr-server',
        '--lib',
        'export_bindings',
        '--',
        '--test-threads=1',
      ],
      {
        cwd: path.join(repoRoot, 'backend'),
        timeout: timeoutMs,
        maxBuffer: 8 * 1024 * 1024,
        env: {
          ...toolEnv,
          TS_RS_EXPORT_DIR: tmpExportDir,
        },
      },
    );

    const exportedFiles = fs
      .readdirSync(tmpExportDir)
      .filter((f) => f.endsWith('.ts'))
      .sort();
    const workingFiles = fs.existsSync(generatedDir)
      ? fs
          .readdirSync(generatedDir)
          .filter((f) => f.endsWith('.ts'))
          .sort()
      : [];

    const exportedSet = new Set(exportedFiles);
    const workingSet = new Set(workingFiles);

    const missingInWorkingTree = exportedFiles.filter((f) => !workingSet.has(f));
    const extraInWorkingTree = workingFiles.filter((f) => !exportedSet.has(f));
    const staleFiles = [];

    for (const fileName of exportedFiles) {
      if (!workingSet.has(fileName)) continue;
      const expectedText = fs.readFileSync(path.join(tmpExportDir, fileName), 'utf8');
      const actualText = fs.readFileSync(path.join(generatedDir, fileName), 'utf8');
      if (expectedText !== actualText) {
        staleFiles.push(fileName);
      }
    }

    let uncommittedGitChanges = [];
    try {
      const gitOut = execFileSync(
        'git',
        ['-C', repoRoot, 'status', '--porcelain', '--', 'frontend/src/lib/api/generated'],
        { encoding: 'utf8', timeout: 3000, env: toolEnv },
      ).trim();
      if (gitOut) {
        uncommittedGitChanges = gitOut.split('\n').map((l) => l.trim()).filter(Boolean);
      }
    } catch {
      // Ignore if not a git checkout.
    }

    const inSync =
      missingInWorkingTree.length === 0 &&
      extraInWorkingTree.length === 0 &&
      staleFiles.length === 0;

    const summaryLines = [];
    if (inSync) {
      summaryLines.push(
        `API types in frontend/src/lib/api/generated/ (${exportedFiles.length} DTO files) match current Rust structs.`,
      );
      if (uncommittedGitChanges.length > 0) {
        summaryLines.push(
          `Note: ${uncommittedGitChanges.length} generated DTO file(s) have uncommitted working-tree changes (${uncommittedGitChanges.join(', ')}).`,
        );
      }
    } else {
      summaryLines.push(
        'API types in frontend/src/lib/api/generated/ are out of sync with Rust DTOs. Run `scripts/generate-api-types.sh`:',
      );
      if (missingInWorkingTree.length > 0) {
        summaryLines.push(`  Missing (${missingInWorkingTree.length}): ${missingInWorkingTree.join(', ')}`);
      }
      if (extraInWorkingTree.length > 0) {
        summaryLines.push(`  Extra (${extraInWorkingTree.length}): ${extraInWorkingTree.join(', ')}`);
      }
      if (staleFiles.length > 0) {
        summaryLines.push(`  Modified (${staleFiles.length}): ${staleFiles.join(', ')}`);
      }
    }

    const cargoNotes = stripAnsi(`${stdout}\n${stderr}`).trim();
    const output = cargoNotes
      ? `${summaryLines.join('\n')}\n${cargoNotes}`
      : summaryLines.join('\n');

    return {
      check: 'ts_bindings',
      ok: inSync,
      ...(inSync ? {} : { exit_code: 1 }),
      duration_ms: Date.now() - started,
      exported_dto_count: exportedFiles.length,
      uncommitted_git_changes: uncommittedGitChanges,
      output: truncateOutput(output, inSync ? 3000 : 6000),
    };
  } catch (err) {
    const combined = stripAnsi(
      `${err?.stdout || ''}\n${err?.stderr || ''}\n${err?.message || ''}`,
    ).trim();
    return {
      check: 'ts_bindings',
      ok: false,
      exit_code: err?.code ?? 1,
      killed_by_timeout: Boolean(err?.killed),
      duration_ms: Date.now() - started,
      output: truncateOutput(combined, 6000),
    };
  } finally {
    fs.rmSync(tmpExportDir, { recursive: true, force: true });
  }
}

export function createLocalTools({ repoRoot, client }) {
  const generatedDir = path.join(repoRoot, 'frontend/src/lib/api/generated');
  const coreUiDir = path.join(repoRoot, 'core-ui');
  const routesDir = path.join(repoRoot, 'frontend/src/routes');

  return [
    // 9. flasharr_api_contract
    {
      name: 'flasharr_api_contract',
      description:
        'Offline local-repo API contract explorer: parses `backend/crates/server/src/http/routes/mod.rs` (all 121+ REST/WS routes), ' +
        'reads `ts-rs` generated TypeScript DTOs in `frontend/src/lib/api/generated/*.ts`, and cross-references frontend `/api/*` call sites.',
      annotations: {
        title: 'Flasharr API Route & ts-rs DTO Contract Explorer',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
      },
      inputSchema: {
        type: 'object',
        properties: {
          search: {
            type: 'string',
            description:
              'Case-insensitive filter matching route path, handler module, or ts-rs DTO name (e.g. "doctor", "verdict", "subtitles", "acquisitions").',
          },
          verb: {
            type: 'string',
            enum: ['GET', 'POST', 'PUT', 'PATCH', 'DELETE'],
            description: 'Optional HTTP method filter.',
          },
          dto: {
            type: 'string',
            description:
              'Exact or partial ts-rs DTO name (e.g. "SystemDoctorReportDto" or "ReleaseVerdictDto") to read full TypeScript definitions.',
          },
          include_referenced_dtos: {
            type: 'boolean',
            description: 'When reading `dto`, also inline 1 level of imported sibling DTO types (default true).',
          },
          limit: {
            type: 'integer',
            minimum: 1,
            maximum: 200,
            description: 'Maximum routes/DTO names to list (default 60).',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const limit = clampInt(args.limit, 60, 1, 200);
        const searchLower = args.search ? String(args.search).trim().toLowerCase() : '';
        const verbFilter = args.verb ? String(args.verb).trim().toUpperCase() : '';

        const allRoutes = parseBackendRoutes(repoRoot);
        const matchingRoutes = allRoutes.filter((r) => {
          if (verbFilter && r.verb !== verbFilter) return false;
          if (!searchLower) return true;
          return (
            r.path.toLowerCase().includes(searchLower) ||
            r.handler.toLowerCase().includes(searchLower) ||
            r.verb.toLowerCase().includes(searchLower)
          );
        });

        let dtoFiles = fs.existsSync(generatedDir)
          ? fs
              .readdirSync(generatedDir)
              .filter((f) => f.endsWith('.ts'))
              .sort()
          : [];
        let useGitFallback = false;
        if (dtoFiles.length === 0) {
          try {
            const treeOut = execFileSync(
              'git',
              ['-C', repoRoot, 'ls-tree', '--name-only', 'HEAD', 'frontend/src/lib/api/generated/'],
              { encoding: 'utf8', timeout: 3000 },
            );
            dtoFiles = treeOut
              .split('\n')
              .map((line) => path.basename(line.trim()))
              .filter((f) => f.endsWith('.ts'))
              .sort();
            useGitFallback = dtoFiles.length > 0;
          } catch {
            dtoFiles = [];
          }
        }

        const readGeneratedDtoSource = (dtoName) => {
          if (!/^[A-Za-z0-9_]+$/.test(dtoName)) return null;
          const targetFile = path.join(generatedDir, `${dtoName}.ts`);
          if (isInsideDir(generatedDir, targetFile) && fs.existsSync(targetFile)) {
            return fs.readFileSync(targetFile, 'utf8').trim();
          }
          if (useGitFallback) {
            try {
              return execFileSync(
                'git',
                ['-C', repoRoot, 'show', `HEAD:frontend/src/lib/api/generated/${dtoName}.ts`],
                { encoding: 'utf8', timeout: 3000 },
              ).trim();
            } catch {
              return null;
            }
          }
          return null;
        };

        const allDtoNames = dtoFiles.map((f) => f.replace(/\.ts$/, ''));
        const matchingDtoNames = searchLower
          ? allDtoNames.filter((name) => name.toLowerCase().includes(searchLower))
          : allDtoNames;

        // Optional exact/partial DTO source read with strict path-containment guard.
        const dtoDefinitions = {};
        if (args.dto) {
          const rawDto = String(args.dto).trim().replace(/\.ts$/, '');
          if (!/^[A-Za-z0-9_]+$/.test(rawDto)) {
            return jsonToolResult(
              { error: 'Invalid dto name: only alphanumeric characters and underscores are allowed.' },
              true,
            );
          }
          const exactOrPartial = allDtoNames.filter(
            (n) =>
              n.toLowerCase() === rawDto.toLowerCase() ||
              n.toLowerCase().includes(rawDto.toLowerCase()),
          );
          const selected = exactOrPartial.slice(0, 8);
          const includeRefs = args.include_referenced_dtos !== false;

          for (const dtoName of selected) {
            const content = readGeneratedDtoSource(dtoName);
            if (!content) continue;
            dtoDefinitions[dtoName] = content;

            if (includeRefs) {
              const importRegex = /from\s+["']\.\/([A-Za-z0-9_]+)(?:\.js|\.ts)?["']/g;
              let im;
              while ((im = importRegex.exec(content)) !== null) {
                const refName = im[1];
                if (dtoDefinitions[refName]) continue;
                const refContent = readGeneratedDtoSource(refName);
                if (refContent) {
                  dtoDefinitions[refName] = refContent;
                }
              }
            }
          }
        }

        // Cross-reference frontend `/api/` usages when `search` is given.
        let frontendCallSites = [];
        if (searchLower) {
          const frontendSrc = path.join(repoRoot, 'frontend/src');
          const files = walkFiles(
            frontendSrc,
            (full, name) =>
              (name.endsWith('.ts') || name.endsWith('.svelte')) &&
              !name.endsWith('.test.ts') &&
              !full.includes(`${path.sep}generated${path.sep}`),
          );
          for (const file of files) {
            const src = fs.readFileSync(file, 'utf8');
            const lines = src.split('\n');
            for (let i = 0; i < lines.length; i += 1) {
              const line = lines[i];
              if (line.includes('/api/') && line.toLowerCase().includes(searchLower)) {
                frontendCallSites.push({
                  file: path.relative(repoRoot, file).split(path.sep).join('/'),
                  line: i + 1,
                  snippet: line.trim().slice(0, 160),
                });
                if (frontendCallSites.length >= 25) break;
              }
            }
            if (frontendCallSites.length >= 25) break;
          }
        }

        return jsonToolResult({
          total_registered_routes: allRoutes.length,
          matched_routes_count: matchingRoutes.length,
          routes: matchingRoutes.slice(0, limit),
          total_generated_dtos: allDtoNames.length,
          matched_dtos_count: matchingDtoNames.length,
          dtos: matchingDtoNames.slice(0, limit),
          dto_definitions: Object.keys(dtoDefinitions).length > 0 ? dtoDefinitions : undefined,
          frontend_call_sites: searchLower ? frontendCallSites : undefined,
          reminder:
            'After editing any Rust DTO in backend/crates/server/src/http/dto/, run `scripts/generate-api-types.sh` so ts-rs bindings stay in sync.',
        });
      },
    },

    // 10. flasharr_ui_kit
    {
      name: 'flasharr_ui_kit',
      description:
        'Offline Cyber-Dark Elite (`@media-set/core-ui`) design system explorer: returns `--cui-*` and `--ux-*` CSS tokens from ' +
        '`core-ui/styles/tokens.css`, Svelte 5 component `$props()` contracts (`Button`, `Badge`, `Modal`, `MediaCard`, ' +
        '`MediaShelf`, `ErrorState`, `Tooltip`, `UserAvatar`), `anime.js` v4 transitions/actions, and Flasharr CSS guardrails.',
      annotations: {
        title: 'Flasharr Cyber-Dark UI Kit & Token Explorer',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
      },
      inputSchema: {
        type: 'object',
        properties: {
          category: {
            type: 'string',
            enum: [
              'all',
              'brand_semantic',
              'score',
              'surface',
              'glass_glow',
              'input',
              'typography',
              'spacing',
              'radius',
              'motion',
              'z_index',
              'layout_touch',
              'ux_bridge',
            ],
            description: 'Optional `--cui-*` / `--ux-*` token category filter (default: "all").',
          },
          search: {
            type: 'string',
            description: 'Optional case-insensitive token/component substring filter (e.g. "glass", "score", "ease", "ux").',
          },
          component: {
            type: 'string',
            description:
              'Optional component name (e.g. "Button", "Badge", "Modal", "MediaCard", "MediaShelf", "ErrorState", "Tooltip", "UserAvatar") to extract its TypeScript Props & usage.',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const allTokens = parseUiTokens(repoRoot);
        const category = args.category && args.category !== 'all' ? String(args.category) : '';
        const searchLower = args.search ? String(args.search).trim().toLowerCase() : '';

        const tokens = allTokens.filter((t) => {
          if (category && t.category !== category) return false;
          if (!searchLower) return true;
          return (
            t.name.toLowerCase().includes(searchLower) ||
            t.value.toLowerCase().includes(searchLower) ||
            t.category.toLowerCase().includes(searchLower)
          );
        });

        const stylesDir = path.join(coreUiDir, 'styles');
        const stylesheets = fs.existsSync(stylesDir)
          ? fs
              .readdirSync(stylesDir)
              .filter((f) => f.endsWith('.css'))
              .sort()
          : [];

        const compDir = path.join(coreUiDir, 'src/lib/components');
        const compFiles = fs.existsSync(compDir)
          ? fs
              .readdirSync(compDir)
              .filter((f) => f.endsWith('.svelte'))
              .sort()
          : [];
        const availableComponents = compFiles.map((f) => f.replace(/\.svelte$/, ''));

        let componentContract = null;
        if (args.component) {
          const wanted = String(args.component)
            .trim()
            .replace(/\.svelte$/i, '')
            .toLowerCase();
          const matchedFile = compFiles.find(
            (f) => f.replace(/\.svelte$/, '').toLowerCase() === wanted,
          );
          if (!matchedFile) {
            return jsonToolResult(
              {
                error: `Unknown core-ui component "${args.component}". Available: ${availableComponents.join(', ')}`,
              },
              true,
            );
          }
          const fullCompPath = path.join(compDir, matchedFile);
          if (!isInsideDir(compDir, fullCompPath)) {
            return jsonToolResult({ error: 'Invalid component path.' }, true);
          }
          const src = fs.readFileSync(fullCompPath, 'utf8');
          const scripts = [];
          const scriptRegex = /<script[^>]*>([\s\S]*?)<\/script>/g;
          let sm;
          while ((sm = scriptRegex.exec(src)) !== null) {
            scripts.push(sm[0].trim());
          }
          componentContract = {
            component: matchedFile.replace(/\.svelte$/, ''),
            import_statement: `import { ${matchedFile.replace(/\.svelte$/, '')} } from '@media-set/core-ui';`,
            file: `core-ui/src/lib/components/${matchedFile}`,
            script_blocks: scripts,
          };
        }

        return jsonToolResult({
          package: '@media-set/core-ui',
          stylesheets,
          components: availableComponents,
          animations_module: {
            import_from: '@media-set/core-ui/animations',
            transitions: ['animeFade', 'animeFly', 'animeSlide', 'animePop', 'animeSlideDown'],
            actions: ['stagger', 'countUp', 'revealOnScroll', 'animateRing'],
            helpers: ['animatePageEntrance', 'animate', 'animeStagger', 'set', 'createTimeline'],
          },
          utilities: [
            'toasts',
            'createToastStore',
            'typeBadgeVariant',
            'stripVietnameseDiacritics',
            'normalizeTitle',
          ],
          token_count: tokens.length,
          tokens,
          component_contract: componentContract,
          cyber_dark_guardrails: [
            'Dark-only theme: always use `--cui-*` (or `--ux-*` bridge) tokens from core-ui/styles/tokens.css; never add light-mode media queries or `[data-theme="light"]`.',
            'For alpha/translucency on CSS variables, ALWAYS use `color-mix(in srgb, var(--cui-primary) 20%, transparent)` — NEVER invalid `var(--cui-primary)33` or `var(--cui-primary) 33` hex concatenation.',
            'Touch targets must preserve `--cui-touch-min` (44px) minimum interactive height.',
            'Never call `fetch(` or `new WebSocket(` in Svelte components; route all HTTP through `$lib/api/client` and realtime through `$lib/api/socket` (`realtime()`).',
          ],
        });
      },
    },

    // 11. flasharr_check_fast
    {
      name: 'flasharr_check_fast',
      description:
        'Runs allowlisted, strictly non-destructive, bounded-timeout local repository verification checks without polluting stdout: ' +
        '`architecture` (scripts/check-architecture.sh, <1s), `ts_bindings` (ephemeral TS_RS_EXPORT_DIR diff against frontend/src/lib/api/generated/ without mutating working tree), ' +
        '`frontend_check` (svelte-check), `frontend_lint` (eslint + prettier --check), and `cargo_check` (workspace or single crate).',
      annotations: {
        title: 'Flasharr Fast Local Architecture & Type Checker',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: false,
      },
      inputSchema: {
        type: 'object',
        properties: {
          checks: {
            type: 'array',
            items: {
              type: 'string',
              enum: ALLOWED_CHECKS,
            },
            description:
              'Checks to run in order (default: ["architecture"]). Options: architecture, ts_bindings, frontend_check, frontend_lint, cargo_check.',
          },
          crate: {
            type: 'string',
            enum: [...ALLOWED_CRATES],
            description:
              'Optional single Rust crate to narrow `cargo_check` (e.g. "flasharr-core" or "flasharr-server").',
          },
          timeout_ms: {
            type: 'integer',
            minimum: 2000,
            maximum: 180000,
            description: 'Per-check timeout in milliseconds (2000..180000, default 90000).',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const checks =
          Array.isArray(args.checks) && args.checks.length > 0
            ? args.checks.map((c) => String(c))
            : ['architecture'];

        for (const c of checks) {
          if (!ALLOWED_CHECKS.includes(c)) {
            return jsonToolResult(
              { error: `Unknown check "${c}". Allowed: ${ALLOWED_CHECKS.join(', ')}` },
              true,
            );
          }
        }

        if (args.crate && !ALLOWED_CRATES.has(String(args.crate))) {
          return jsonToolResult(
            {
              error: `Unknown crate "${args.crate}". Allowed: ${[...ALLOWED_CRATES].join(', ')}`,
            },
            true,
          );
        }

        const timeoutMs = clampInt(args.timeout_ms, 90_000, 2000, 180_000);
        const toolEnv = buildToolEnv(process.env);
        const results = [];
        let allPassed = true;

        for (const checkName of checks) {
          if (checkName === 'ts_bindings') {
            const tsRes = await runNonDestructiveTsBindingsCheck({
              repoRoot,
              timeoutMs,
              toolEnv,
            });
            if (!tsRes.ok) allPassed = false;
            results.push(tsRes);
            continue;
          }

          let cmd;
          let cmdArgs;
          let cwd = repoRoot;

          if (checkName === 'architecture') {
            cmd = 'bash';
            cmdArgs = [path.join(repoRoot, 'scripts/check-architecture.sh')];
          } else if (checkName === 'frontend_check') {
            cmd = 'npm';
            cmdArgs = ['run', 'check'];
            cwd = path.join(repoRoot, 'frontend');
          } else if (checkName === 'frontend_lint') {
            cmd = 'npm';
            cmdArgs = ['run', 'lint'];
            cwd = path.join(repoRoot, 'frontend');
          } else if (checkName === 'cargo_check') {
            cmd = 'cargo';
            cmdArgs = args.crate
              ? ['check', '-p', String(args.crate), '--all-targets']
              : ['check', '--workspace', '--all-targets'];
            cwd = path.join(repoRoot, 'backend');
          }

          const started = Date.now();
          try {
            const { stdout, stderr } = await execFileAsync(cmd, cmdArgs, {
              cwd,
              timeout: timeoutMs,
              maxBuffer: 8 * 1024 * 1024,
              env: toolEnv,
            });
            const combined = stripAnsi(`${stdout}\n${stderr}`).trim();
            results.push({
              check: checkName,
              ok: true,
              duration_ms: Date.now() - started,
              output: truncateOutput(combined, 3000),
            });
          } catch (err) {
            allPassed = false;
            const combined = stripAnsi(
              `${err?.stdout || ''}\n${err?.stderr || ''}\n${err?.message || ''}`,
            ).trim();
            results.push({
              check: checkName,
              ok: false,
              exit_code: err?.code ?? 1,
              killed_by_timeout: Boolean(err?.killed),
              duration_ms: Date.now() - started,
              output: truncateOutput(combined, 6000),
            });
          }
        }

        return jsonToolResult(
          {
            all_passed: allPassed,
            results,
          },
          !allPassed,
        );
      },
    },

    // 12. flasharr_ui_probe
    {
      name: 'flasharr_ui_probe',
      description:
        'Probes Flasharr Svelte 5 UI both statically (route map under `frontend/src/routes/`, shared components/styles in `frontend/src/lib/` & `core-ui/`, ' +
        'single-fetch gateway, single-WebSocket gateway, dark-only theme, and `--cui-*` hex-alpha CSS lint) and optionally over HTTP against a live Flasharr URL ' +
        '(verifying SPA shell HTML, static bundle tags, and `/api/*` JSON 404 separation).',
      annotations: {
        title: 'Flasharr Frontend Route & SPA Shell Probe',
        readOnlyHint: true,
        destructiveHint: false,
        idempotentHint: true,
        openWorldHint: true,
      },
      inputSchema: {
        type: 'object',
        properties: {
          route: {
            type: 'string',
            description:
              'Optional route path to inspect (e.g. "/", "/discover", "/library", "/arr/settings", "/collection/[id]"). Defaults to all routes + shared components.',
          },
          probe_http: {
            type: 'boolean',
            description:
              'When true, also performs an HTTP probe against `base_url` (or FLASHARR_MCP_URL) for the SPA shell and `/api/*` JSON 404 contract (default false unless `base_url` is passed).',
          },
          base_url: {
            type: 'string',
            description: 'Optional live Flasharr URL to HTTP-probe (e.g. "http://192.168.1.112:8686").',
          },
        },
        additionalProperties: false,
      },
      async handler(args = {}) {
        const allowlists = {
          fetchAllow: loadCountAllowlist(path.join(repoRoot, 'scripts/frontend-fetch-allowlist.txt')),
          sizeAllow: loadCountAllowlist(path.join(repoRoot, 'scripts/frontend-size-allowlist.txt')),
        };

        const issuesByFile = new Map();
        const getLintIssues = (absFile) => {
          const resolved = path.resolve(absFile);
          if (!issuesByFile.has(resolved)) {
            issuesByFile.set(resolved, lintFrontendFile(repoRoot, resolved, allowlists));
          }
          return issuesByFile.get(resolved);
        };

        const routeMarkerFiles = walkFiles(
          routesDir,
          (_full, name) => name === '+page.svelte' || name === '+layout.svelte',
        ).sort();

        // Deduplicate route directories so a directory with both +layout.svelte and +page.svelte is scanned once.
        const routeDirs = new Map();
        for (const marker of routeMarkerFiles) {
          const dir = path.dirname(marker);
          const existing = routeDirs.get(dir) || { hasPage: false, hasLayout: false };
          if (path.basename(marker) === '+page.svelte') existing.hasPage = true;
          if (path.basename(marker) === '+layout.svelte') existing.hasLayout = true;
          routeDirs.set(dir, existing);
        }

        const routeEntries = [];
        const routeFilter = args.route ? String(args.route).trim() : '';

        for (const [dir, meta] of routeDirs.entries()) {
          const relFromRoutes = path.relative(routesDir, dir).split(path.sep).join('/');
          const urlPattern = relFromRoutes === '' ? '/' : `/${relFromRoutes}`;
          if (
            routeFilter &&
            urlPattern !== routeFilter &&
            !urlPattern.includes(routeFilter.replace(/^\/+/, ''))
          ) {
            continue;
          }

          const dirFiles = fs
            .readdirSync(dir)
            .filter((f) => f.endsWith('.svelte') || f.endsWith('.ts') || f.endsWith('.css'))
            .sort();

          const dirIssues = [];
          for (const df of dirFiles) {
            dirIssues.push(...getLintIssues(path.join(dir, df)));
          }

          if (meta.hasPage) {
            routeEntries.push({
              route: urlPattern,
              files: dirFiles.map((df) =>
                path.relative(repoRoot, path.join(dir, df)).split(path.sep).join('/'),
              ),
              issues: dirIssues,
            });
          }
        }

        // When running a full workspace probe (no single-route filter), also lint shared components & styles
        // under `frontend/src/lib/` and `core-ui/{src,styles}/` so component violations are never missed.
        const sharedIssues = [];
        let scannedSharedFiles = 0;
        if (!routeFilter) {
          const sharedRoots = [
            path.join(repoRoot, 'frontend/src/lib'),
            path.join(repoRoot, 'frontend/src/app.css'),
            path.join(coreUiDir, 'src'),
            path.join(coreUiDir, 'styles'),
          ];
          for (const sr of sharedRoots) {
            if (!fs.existsSync(sr)) continue;
            const stat = fs.statSync(sr);
            if (stat.isFile()) {
              scannedSharedFiles += 1;
              sharedIssues.push(...getLintIssues(sr));
            } else {
              const files = walkFiles(
                sr,
                (full, name) =>
                  (name.endsWith('.svelte') || name.endsWith('.ts') || name.endsWith('.css')) &&
                  !full.includes(`${path.sep}generated${path.sep}`),
              );
              for (const f of files) {
                scannedSharedFiles += 1;
                sharedIssues.push(...getLintIssues(f));
              }
            }
          }
        }

        // Total unique issues across every deduplicated file scanned in this probe.
        const allUniqueIssues = [];
        for (const fileIssues of issuesByFile.values()) {
          allUniqueIssues.push(...fileIssues);
        }

        let httpProbe = null;
        const shouldProbeHttp = Boolean(args.probe_http || args.base_url);
        if (shouldProbeHttp) {
          const baseUrl = client.normalizeBaseUrl(args.base_url);
          const concretePath =
            routeFilter && !routeFilter.includes('[')
              ? routeFilter.startsWith('/')
                ? routeFilter
                : `/${routeFilter}`
              : '/';
          if (concretePath.startsWith('/api')) {
            return jsonToolResult(
              { error: 'route for UI SPA probe must be a frontend path, not an /api/* endpoint.' },
              true,
            );
          }

          try {
            const [spaRes, healthRes, api404Res] = await Promise.all([
              client.request('GET', concretePath, { baseUrl, includeAuth: false }),
              client.request('GET', '/api/health', { baseUrl, includeAuth: false }),
              client.request('GET', '/api/__mcp_nonexistent_probe__', {
                baseUrl,
                includeAuth: false,
              }),
            ]);

            const html = spaRes.rawText || '';
            const titleMatch = html.match(/<title>([^<]*)<\/title>/i);
            const scriptSrcs = [...html.matchAll(/<script[^>]+src="([^"]+)"/gi)].map((m) => m[1]);
            const cssHrefs = [
              ...html.matchAll(/<link[^>]+rel="stylesheet"[^>]+href="([^"]+)"/gi),
              ...html.matchAll(/<link[^>]+href="([^"]+\.css[^"]*)"/gi),
            ].map((m) => m[1]);

            httpProbe = {
              target: `${baseUrl}${concretePath}`,
              spa_status: spaRes.status,
              spa_content_type: spaRes.contentType,
              is_html_shell: spaRes.contentType.includes('text/html'),
              html_title: titleMatch ? titleMatch[1].trim() : null,
              script_assets: [...new Set(scriptSrcs)].slice(0, 15),
              stylesheet_assets: [...new Set(cssHrefs)].slice(0, 15),
              health: healthRes.ok ? healthRes.json : { status: healthRes.status },
              api_404_returns_json:
                api404Res.status === 404 && api404Res.json?.error?.code === 'not_found',
            };
          } catch (probeErr) {
            httpProbe = {
              target: baseUrl,
              error: client.scrub(probeErr?.message || String(probeErr)),
            };
          }
        }

        return jsonToolResult({
          matched_routes: routeEntries.length,
          scanned_files_count: issuesByFile.size,
          scanned_shared_files_count: scannedSharedFiles,
          static_guardrail_issues_count: allUniqueIssues.length,
          routes: routeEntries,
          shared_component_issues: sharedIssues.length > 0 ? sharedIssues : undefined,
          http_probe: httpProbe,
        });
      },
    },
  ];
}

function truncateOutput(text, maxChars) {
  if (text.length <= maxChars) return text;
  const headLen = Math.floor(maxChars * 0.45);
  const tailLen = Math.floor(maxChars * 0.45);
  return `${text.slice(0, headLen)}\n... [truncated ${text.length - headLen - tailLen} chars] ...\n${text.slice(-tailLen)}`;
}

/**
 * Exposes read-only MCP Resources for architecture guardrails, UI tokens, API routes, and WS spec.
 */
export function createMcpResources(repoRoot) {
  const resources = [
    {
      uri: 'flasharr://architecture/guardrails',
      name: 'Flasharr Architecture & Guardrails (CLAUDE.md)',
      description: '5-crate hexagonal Rust architecture, M10 auth, and 7 CI-enforced guardrail rules.',
      mimeType: 'text/markdown',
    },
    {
      uri: 'flasharr://ui/tokens',
      name: 'Cyber-Dark Elite CSS Design Tokens',
      description: 'Canonical `--cui-*` design tokens from core-ui/styles/tokens.css.',
      mimeType: 'text/css',
    },
    {
      uri: 'flasharr://api/routes',
      name: 'Flasharr Registered HTTP Route Table',
      description: 'Live JSON snapshot of all production `/api/*` routes parsed from routes/mod.rs.',
      mimeType: 'application/json',
    },
    {
      uri: 'flasharr://ws/protocol',
      name: 'Flasharr Multiplexed /api/ws Realtime Protocol',
      description: 'WebSocket topics, sequence replay, batching, and frame schemas.',
      mimeType: 'text/markdown',
    },
    {
      uri: 'flasharr://rules/workspace',
      name: 'Flasharr Workspace Rules (AGENTS.md)',
      description: 'Versioning, auto-grab defaults, metadata rules, Smart Search, and auth rules.',
      mimeType: 'text/markdown',
    },
  ];

  function readResource(uri) {
    if (uri === 'flasharr://architecture/guardrails') {
      const p = path.join(repoRoot, 'CLAUDE.md');
      return {
        uri,
        mimeType: 'text/markdown',
        text: fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : 'CLAUDE.md not found.',
      };
    }
    if (uri === 'flasharr://ui/tokens') {
      const p = path.join(repoRoot, 'core-ui/styles/tokens.css');
      return {
        uri,
        mimeType: 'text/css',
        text: fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : 'tokens.css not found.',
      };
    }
    if (uri === 'flasharr://api/routes') {
      return {
        uri,
        mimeType: 'application/json',
        text: JSON.stringify(parseBackendRoutes(repoRoot), null, 2),
      };
    }
    if (uri === 'flasharr://ws/protocol') {
      const p = path.join(repoRoot, 'docs/websocket-protocol.md');
      return {
        uri,
        mimeType: 'text/markdown',
        text: fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : 'websocket-protocol.md not found.',
      };
    }
    if (uri === 'flasharr://rules/workspace') {
      const p = path.join(repoRoot, 'AGENTS.md');
      return {
        uri,
        mimeType: 'text/markdown',
        text: fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : 'AGENTS.md not found.',
      };
    }
    return null;
  }

  return { resources, readResource };
}

/**
 * Exposes MCP Prompts for common Flasharr debugging & vibecoding workflows.
 */
export function createMcpPrompts() {
  const prompts = [
    {
      name: 'debug-flasharr-instance',
      description:
        'Run a structured diagnostic sweep (doctor, error logs, plugins, library tasks, and active acquisitions) on a Flasharr instance.',
      arguments: [
        {
          name: 'base_url',
          description: 'Optional Flasharr base URL override (e.g. http://192.168.1.112:8686).',
          required: false,
        },
      ],
    },
    {
      name: 'vibecode-flasharr-feature',
      description:
        'Checklist & tool sequence for implementing a full-stack Rust + Svelte 5 Cyber-Dark feature without breaking Flasharr guardrails.',
      arguments: [
        {
          name: 'feature',
          description: 'Short description of the feature or UI page being built.',
          required: true,
        },
      ],
    },
    {
      name: 'debug-stalled-downloads',
      description:
        'Triage stalled HTTP/Fshare/debrid downloads, slot saturation, and HTTP 429 retry storms.',
      arguments: [
        {
          name: 'base_url',
          description: 'Optional Flasharr base URL override.',
          required: false,
        },
        {
          name: 'acquisition_id',
          description: 'Optional specific acquisition ID to inspect.',
          required: false,
        },
        {
          name: 'query',
          description: 'Optional title substring filter.',
          required: false,
        },
      ],
    },
    {
      name: 'debug-dubbing-pipeline',
      description:
        'Diagnose Dubarr V2 health, batches, review exception cues, and live dubbing WebSocket events.',
      arguments: [
        {
          name: 'base_url',
          description: 'Optional Flasharr base URL override.',
          required: false,
        },
        {
          name: 'batch_id',
          description: 'Optional Dubarr batch ID.',
          required: false,
        },
        {
          name: 'job_id',
          description: 'Optional Dubarr job ID.',
          required: false,
        },
      ],
    },
  ];

  function getPrompt(name, promptArgs = {}) {
    if (name === 'debug-flasharr-instance') {
      const targetNote = promptArgs?.base_url
        ? `Target base_url: ${promptArgs.base_url}`
        : 'Use default configured FLASHARR_MCP_URL.';
      return {
        description: 'Structured Flasharr live diagnostic workflow',
        messages: [
          {
            role: 'user',
            content: {
              type: 'text',
              text:
                `Diagnose the Flasharr instance (${targetNote}):\n` +
                '1. Call `flasharr_health_monitor` with `live: true` to collect ranked incidents, latency, slot utilization, error clusters, and log hotspots.\n' +
                '2. Call `flasharr_doctor` with `live: true` and `only_issues: true` for detailed filesystem, hardlink, and provider diagnostics.\n' +
                '3. Call `flasharr_logs_query` with `level: "WARN"` and `compact: true` to inspect top normalized error patterns.\n' +
                '4. Call `flasharr_plugin_probe` (`only_unhealthy: true`) and `flasharr_acquisitions_inspect` (`only_problems: true`) as needed.\n' +
                '5. Summarize root causes and exact fixes without exposing or modifying secrets.',
            },
          },
        ],
      };
    }
    if (name === 'vibecode-flasharr-feature') {
      const feat = promptArgs?.feature || 'new feature';
      return {
        description: 'Flasharr full-stack vibecoding workflow',
        messages: [
          {
            role: 'user',
            content: {
              type: 'text',
              text:
                `Implement "${feat}" in Flasharr while respecting all 7 architecture guardrails:\n` +
                '1. Call `flasharr_api_contract` to inspect existing `/api/*` routes, `ts-rs` DTOs, and `$lib/api/client` call sites.\n' +
                '2. Call `flasharr_ui_kit` to look up `--cui-*` Cyber-Dark tokens (`color-mix(in srgb, var(--cui-*) N%, transparent)`) and `@media-set/core-ui` components.\n' +
                '3. Route all frontend HTTP calls through `frontend/src/lib/api/` and realtime subscriptions through `realtime()` in `frontend/src/lib/api/socket.ts`.\n' +
                '4. Run `flasharr_check_fast` (`["architecture", "ts_bindings", "frontend_check"]`) and `flasharr_ui_probe` before finishing.',
            },
          },
        ],
      };
    }
    if (name === 'debug-stalled-downloads') {
      const targetNote = promptArgs?.base_url
        ? `Target base_url: ${promptArgs.base_url}`
        : 'Use default configured FLASHARR_MCP_URL.';
      const focus = promptArgs?.acquisition_id
        ? ` Focus acquisition_id: ${promptArgs.acquisition_id}.`
        : promptArgs?.query
          ? ` Filter query: "${promptArgs.query}".`
          : '';
      return {
        description: 'Structured stalled-download and HTTP 429 triage workflow',
        messages: [
          {
            role: 'user',
            content: {
              type: 'text',
              text:
                `Diagnose stalled or failing downloads (${targetNote}).${focus}\n` +
                '1. Call `flasharr_health_monitor` with `sample_window_ms: 3000` to confirm 0-byte stalls vs queued jobs behind `max_concurrent` slots.\n' +
                '2. Call `flasharr_acquisitions_inspect` with `only_problems: true` (or `acquisition_id`) to inspect error clusters and provider breakdown.\n' +
                '3. Call `flasharr_logs_query` with `level: "WARN"` and inspect `top_patterns` (use `exclude_search` to filter noisy unrelated logs).\n' +
                '4. Call `flasharr_ws_replay` with `topics: ["acquisition"]` and `event_kind: "acquisition_changed"` to verify live progress events.',
            },
          },
        ],
      };
    }
    if (name === 'debug-dubbing-pipeline') {
      const targetNote = promptArgs?.base_url
        ? `Target base_url: ${promptArgs.base_url}`
        : 'Use default configured FLASHARR_MCP_URL.';
      const scope = promptArgs?.batch_id
        ? ` Focus batch_id: ${promptArgs.batch_id}.`
        : promptArgs?.job_id
          ? ` Focus job_id: ${promptArgs.job_id}.`
          : '';
      return {
        description: 'Structured Dubarr V2 pipeline debugging workflow',
        messages: [
          {
            role: 'user',
            content: {
              type: 'text',
              text:
                `Diagnose the Dubarr V2 dubbing pipeline (${targetNote}).${scope}\n` +
                '1. Call `flasharr_dubbing_debug` with `view: "overview"` (then `batch_detail` or `job_cues` if IDs are provided).\n' +
                '2. Call `flasharr_logs_query` with `target_prefix: "flasharr_core::app::dubbing"` and `level: "WARN"`.\n' +
                '3. Call `flasharr_ws_replay` with `topics: ["dubbing"]` to inspect realtime status relays.',
            },
          },
        ],
      };
    }
    return null;
  }

  return { prompts, getPrompt };
}
