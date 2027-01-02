import { describe, expect, it } from 'vitest';
import { isStaleChunkError } from './hooks.client';

describe('stale module errors', () => {
  it.each([
    'Failed to fetch dynamically imported module: /_app/immutable/nodes/18.old.js',
    'Expected a JavaScript-or-Wasm module script but the server responded with a MIME type of "text/html".',
    'Expected a JavaScript module script but the server responded with a MIME type of "text/html".',
  ])('recognizes module loading failure: %s', (message) => {
    expect(isStaleChunkError(new TypeError(message))).toBe(true);
  });

  it.each([new Error('Cannot read properties of undefined'), 'HTTP 500', null])(
    'does not reload unrelated errors',
    (error) => {
      expect(isStaleChunkError(error)).toBe(false);
    },
  );
});
