import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// Unit tests: `*.test.ts` next to the code they test, run in Node.
// The SvelteKit plugin provides the `$lib` alias and compiles `.svelte.ts` modules.
export default defineConfig({
  plugins: [sveltekit()],
  test: {
    include: ['src/**/*.test.ts'],
    environment: 'node',
  },
});
