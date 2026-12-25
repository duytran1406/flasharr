import { createRawSnippet } from 'svelte';
import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import {
  Badge,
  Breadcrumb,
  Button,
  ConfirmDialog,
  CuiTableCell,
  Disclosure,
  EmptyState,
  FilterPill,
  MediaCard,
  Modal,
  ProgressBar,
  SegmentedControl,
  SkeletonCard,
  Switch,
  Tag,
  ToastStack,
  Tooltip,
} from '@media-set/core-ui';
import buttonRaw from '../../../../core-ui/src/lib/components/Button.svelte?raw';
import mediaCardRaw from '../../../../core-ui/src/lib/components/MediaCard.svelte?raw';
import tooltipRaw from '../../../../core-ui/src/lib/components/Tooltip.svelte?raw';
import badgeRaw from '../../../../core-ui/src/lib/components/Badge.svelte?raw';
import breadcrumbRaw from '../../../../core-ui/src/lib/components/Breadcrumb.svelte?raw';
import tagRaw from '../../../../core-ui/src/lib/components/Tag.svelte?raw';
import cuiTableCellRaw from '../../../../core-ui/src/lib/components/CuiTableCell.svelte?raw';
import { notifyModalTopLayer, onModalTopLayer } from '../../../../core-ui/src/lib/utils/modalStack';

const text = (value: string) => createRawSnippet(() => ({ render: () => value }));

describe('@media-set/core-ui Obsidian primitives', () => {
  it('Button supports canonical variants, iconOnly, and busy dots without --ux- tokens', () => {
    const html = render(Button, {
      props: { variant: 'primary', size: 'md', loading: true, children: text('Save') },
    }).body;
    expect(html).toContain('data-variant="primary"');
    expect(html).toContain('aria-busy="true"');
    expect(html).toContain('u086-dots');
    expect(buttonRaw).not.toContain('var(--ux-');
    expect(buttonRaw).not.toContain('#fff');
  });

  it('Badge renders canonical tones with main-style chamfer and maps legacy variants cleanly', () => {
    const canonical = render(Badge, {
      props: { tone: 'success', appearance: 'dot', text: 'Ready' },
    }).body;
    expect(canonical).toContain('data-tone="success"');
    expect(canonical).toContain('data-appearance="dot"');
    expect(canonical).toContain('badge-dot');

    const legacy = render(Badge, { props: { variant: 'quality', text: '4K' } }).body;
    expect(legacy).toContain('data-tone="primary"');
    expect(legacy).toContain('badge--mono');
    expect(badgeRaw).toContain('clip-path: polygon(');
    expect(badgeRaw).toContain('text-transform: uppercase;');
    expect(badgeRaw).toContain('font-family: var(--cui-font-mono);');
  });

  it('Tag distinguishes metadata and removable filter tags from Badge', () => {
    const format = render(Tag, { props: { label: 'HDR10', variant: 'format' } }).body;
    expect(format).toContain('cui-tag--format');
    expect(format).toContain('cui-tag--mono');

    const user = render(Tag, { props: { label: '#anime', variant: 'user' } }).body;
    expect(user).toContain('cui-tag--user');
    expect(user).toContain('cui-tag-hash');
    expect(user).not.toContain('##anime');

    const removable = render(Tag, {
      props: { label: 'Sci-Fi', variant: 'filter', removable: true, onRemove() {} },
    }).body;
    expect(removable).toContain('Remove Sci-Fi');
    expect(tagRaw).toContain('border-radius: var(--cui-radius-full);');
    expect(tagRaw).not.toContain('clip-path:');
  });

  it('SegmentedControl and FilterPill expose accessible keyboard/toggle semantics', () => {
    const seg = render(SegmentedControl, {
      props: {
        options: [
          { value: 'movie', label: 'Movies' },
          { value: 'tv', label: 'TV' },
        ],
        value: 'movie',
        typography: 'mono',
        onChange() {},
      },
    }).body;
    expect(seg).toContain('role="tablist"');
    expect(seg).toContain('aria-selected="true"');
    expect(seg).toContain('cui-seg--mono');

    const pill = render(FilterPill, {
      props: { label: 'Genre', variant: 'dropdown', selected: true, expanded: true, count: 2 },
    }).body;
    expect(pill).toContain('aria-haspopup="listbox"');
    expect(pill).toContain('aria-expanded="true"');
    expect(pill).toContain('>2<');
  });

  it('Switch, Disclosure, ProgressBar, EmptyState, and SkeletonCard render cleanly', () => {
    const sw = render(Switch, {
      props: { checked: true, label: 'Monitored', tone: 'secondary' },
    }).body;
    expect(sw).toContain('role="switch"');
    expect(sw).toContain('aria-checked="true"');
    expect(sw).toContain('cui-switch-row--secondary');

    const disc = render(Disclosure, {
      props: { open: true, trigger: text('Season 1'), children: text('<p>Episodes</p>') },
    }).body;
    expect(disc).toContain('aria-expanded="true"');
    expect(disc).toContain('Episodes');

    const prog = render(ProgressBar, { props: { label: 'Downloading', value: 42 } }).body;
    expect(prog).toContain('role="progressbar"');
    expect(prog).toContain('aria-valuenow="42"');

    const empty = render(EmptyState, {
      props: { title: 'Nothing here', description: 'Try clearing filters.' },
    }).body;
    expect(empty).toContain('Nothing here');

    const sk = render(SkeletonCard, { props: { aspect: 'poster', count: 2 } }).body;
    expect(sk.match(/cui-skeleton-card/g)).toHaveLength(2);
  });

  it('Modal supports flat surface, sheet presentation, built-in header, and ConfirmDialog', () => {
    const flat = render(Modal, {
      props: {
        open: true,
        onClose() {},
        size: 'xl',
        surface: 'flat',
        presentation: 'sheet',
        title: 'Smart Search',
        subtitle: 'Streaming sources',
      },
    }).body;
    expect(flat).toContain('data-surface="flat"');
    expect(flat).toContain('data-presentation="sheet"');
    expect(flat).toContain('Close Smart Search');

    const confirm = render(ConfirmDialog, {
      props: {
        open: true,
        onClose() {},
        onConfirm() {},
        title: 'Delete title',
        tone: 'danger',
        confirmText: 'Dune',
      },
    }).body;
    expect(confirm).toContain('Delete title');
    expect(confirm).toMatch(/Type <strong[^>]*>Dune<\/strong> to confirm/);
  });

  it('Tooltip uses Obsidian surface-3 instead of inverted --ux-ink background', () => {
    const html = render(Tooltip, {
      props: { text: 'Copy', shortcut: 'C', children: text('<button>Go</button>') },
    }).body;
    expect(html).toContain('role="tooltip"');
    expect(tooltipRaw).not.toContain('var(--ux-ink)');
    expect(tooltipRaw).not.toContain('var(--ux-page)');
    expect(tooltipRaw).toContain('var(--cui-surface-3)');
  });

  it('MediaCard removes status pill, renders main-style series bottom bar, and enforces token hygiene', () => {
    const grid = render(MediaCard, {
      props: {
        title: 'Dune',
        year: 2024,
        rating: 8.5,
        mediaType: 'movie',
        status: { label: 'In Library', color: 'var(--cui-success)' },
        footerTags: ['4K', 'HDR'],
      },
    }).body;
    expect(grid).toContain('Dune');
    expect(grid).toContain('In Library');
    expect(grid).toContain('HDR');
    expect(grid).toContain('cui-status-strip');
    expect(grid).not.toContain('cui-mc-status');

    const series = render(MediaCard, {
      props: {
        title: 'Severance',
        year: 2022,
        mediaType: 'tv',
        status: { label: 'Monitored · incomplete', color: 'var(--cui-danger)' },
        coverage: { owned: 7, total: 12, label: 'released episodes', percent: 58 },
      },
    }).body;
    expect(series).toContain('cui-mc-progress');
    expect(series).toContain('7/12');
    expect(series).not.toContain('cui-status-strip');
    expect(series).not.toContain('cui-mc-status');

    const list = render(MediaCard, {
      props: { title: 'Severance', density: 'list', year: 2022, href: '/library/series/1' },
    }).body;
    expect(list).toContain('cui-media-list');

    expect(mediaCardRaw).not.toContain('cui-mc-status');
    expect(mediaCardRaw).toContain('--cui-control-radius-inner');
    expect(mediaCardRaw).toContain('--cui-border-accent-hover');
    expect(mediaCardRaw).toContain('--cui-control-glow');
    expect(mediaCardRaw).not.toContain('rgba(0, 243, 255');
    expect(mediaCardRaw).not.toContain('clip-path');
  });

  it('ToastStack renders popover top-layer host and tracks modal promotions cleanly', () => {
    const html = render(ToastStack).body;
    expect(html).toContain('aria-label="Notifications"');
    expect(html).toContain('popover="manual"');

    const cb = vi.fn();
    const unsub = onModalTopLayer(cb);
    notifyModalTopLayer();
    expect(cb).toHaveBeenCalledTimes(1);
    unsub();
    notifyModalTopLayer();
    expect(cb).toHaveBeenCalledTimes(1);
  });

  it('Breadcrumb keeps 4-step trails open on desktop and folds on threshold or 5+ items', () => {
    const fourSteps = render(Breadcrumb, {
      props: {
        items: [
          { label: 'Home', href: '/', isHome: true },
          { label: 'Library', href: '/library' },
          { label: 'Series', href: '/library?tab=tv' },
          { label: 'Severance' },
        ],
        currentAsHeading: false,
      },
    }).body;
    expect(fourSteps).toContain('aria-label="Breadcrumb"');
    expect(fourSteps).toContain('aria-label="Home"');
    expect(fourSteps).toContain('aria-current="page"');
    expect(fourSteps).not.toContain('Show 2 hidden steps');
    expect(fourSteps).not.toContain('<h1');

    const folded = render(Breadcrumb, {
      props: {
        items: [
          { label: 'Home', href: '/', isHome: true },
          { label: 'Library', href: '/library' },
          { label: 'Series', href: '/library?tab=tv' },
          { label: 'Severance' },
        ],
        foldThreshold: 4,
      },
    }).body;
    expect(folded).toContain('Show 2 hidden steps');
    expect(folded).toContain('aria-expanded="false"');

    const heading = render(Breadcrumb, {
      props: {
        items: [{ label: 'Home', href: '/', isHome: true }, { label: 'Downloads' }],
        currentAsHeading: true,
      },
    }).body;
    expect(heading).toContain('<h1');
    expect(heading).toContain('Downloads');
    expect(breadcrumbRaw).not.toContain('var(--ux-');
    expect(breadcrumbRaw).toContain('Lucian UX/UI Prompt #415');
  });

  it('CuiTableCell renders status edge line, banner slot, collapsible content, and obeys token hygiene', () => {
    const html = render(CuiTableCell, {
      props: {
        statusColor: 'var(--cui-danger)',
        statusLabel: 'Missing',
        collapsible: true,
        expanded: true,
        expandLabel: 'Toggle Severance',
        banner: text('<span class="test-banner">TV</span>'),
        lead: text('<span>Severance</span>'),
        cells: text('<td>Series</td>'),
        expandedContent: text('<tr class="test-child"><td>S01E01</td></tr>'),
      },
    }).body;
    expect(html).toContain('cui-table-cell');
    expect(html).toContain('--cui-cell-status: var(--cui-danger);');
    expect(html).toContain('cui-tc-banner');
    expect(html).toContain('test-banner');
    expect(html).toContain('Toggle Severance');
    expect(html).toContain('aria-expanded="true"');
    expect(html).toContain('test-child');

    expect(cuiTableCellRaw).toContain('Lucian UX/UI Prompt #038');
    expect(cuiTableCellRaw).not.toContain('var(--ux-');
    expect(cuiTableCellRaw).not.toContain('border-left');
    expect(cuiTableCellRaw).not.toContain('rgba(0, 243, 255');
  });
});
