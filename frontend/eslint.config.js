// ESLint flat config (eslint 10, typescript-eslint 8, eslint-plugin-svelte 3),
// following the TypeScript example in eslint-plugin-svelte's README.
//
// Scope: for now only the new API client (src/lib/api) and the shared formatters
// (src/lib/utils/format*.ts) are linted, so existing code does not fail CI. The
// paths are listed in the `lint` script in package.json; widen them as each
// slice rewrites its screens (docs/refactor/tasks).
import { defineConfig } from 'eslint/config';
import svelte from 'eslint-plugin-svelte';
import ts from 'typescript-eslint';

import svelteConfig from './svelte.config.js';

export default defineConfig(
  {
    ignores: ['.svelte-kit/**', 'build/**', 'node_modules/**', 'src/lib/api/generated/**'],
  },
  ts.configs.recommended,
  svelte.configs.recommended,
  {
    languageOptions: {
      parserOptions: {
        // Keep this consistent for TypeScript and Svelte files to avoid project reloads.
        extraFileExtensions: ['.svelte'],
      },
    },
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts', '**/*.svelte.js'],
    languageOptions: {
      parserOptions: {
        projectService: true,
        parser: ts.parser,
        svelteConfig,
      },
    },
  },
);
