import { describe, expect, it } from 'vitest';
import panelsRaw from './ExpandingPanels.svelte?raw';

// Exercise the actual handler body without a browser or duplicated implementation.
const body = panelsRaw.match(
  /function onStripKeydown\(e: KeyboardEvent, idx: number\) \{([\s\S]*?)\n  \}/,
)?.[1];
if (!body) throw new Error('ExpandingPanels keyboard handler missing');
const navigate = new Function('e', 'idx', 'items', 'openIndex', 'buttonRefs', body);

describe('ExpandingPanels keyboard navigation', () => {
  it('binds keyboard handling only on trigger buttons and keeps collapsed controls inert', () => {
    expect(panelsRaw).toContain('onkeydown={(e) => onStripKeydown(e, idx)}');
    expect(panelsRaw.match(/onkeydown=/g)).toHaveLength(1);
    expect(panelsRaw).toContain('inert={!isOpen ? true : undefined}');
    expect(panelsRaw).toContain('aria-expanded={isOpen}');
  });

  it.each([
    ['ArrowRight', 0, 1],
    ['ArrowDown', 0, 1],
    ['ArrowLeft', 0, 5],
    ['ArrowUp', 0, 5],
    ['Home', 4, 0],
    ['End', 0, 5],
    ['ArrowRight', 5, 0],
  ])('%s activates and focuses the expected header', (key, start, expected) => {
    let activated = -1;
    let focused = -1;
    let prevented = false;
    const refs = Array.from({ length: 6 }, (_, index) => ({
      focus: () => {
        focused = index;
      },
    }));
    navigate(
      {
        key,
        preventDefault: () => {
          prevented = true;
        },
      },
      start,
      refs,
      (index: number) => {
        activated = index;
      },
      refs,
    );
    expect([activated, focused, prevented]).toEqual([expected, expected, true]);
  });

  it('leaves other keys untouched for native activation and tab focus', () => {
    for (const key of ['Tab', 'Enter', ' ', 'Escape']) {
      navigate(
        {
          key,
          preventDefault: () => {
            throw new Error('Unexpected interception');
          },
        },
        0,
        [],
        () => {
          throw new Error('Unexpected activation');
        },
        [],
      );
    }
  });
});
