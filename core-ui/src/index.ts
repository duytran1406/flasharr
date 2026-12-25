/**
 * @media-set/core-ui — shared Svelte 5 UI kit (Flasharr Obsidian design system).
 *
 * Global styles live in ./styles/*.css and are imported by the app's CSS entry.
 */

export { default as Button } from './lib/components/Button.svelte';
export type { ButtonVariant, ButtonSize } from './lib/components/Button.svelte';
export { default as PrimaryButton } from './lib/components/PrimaryButton.svelte';
export type { PrimaryButtonSize } from './lib/components/PrimaryButton.svelte';

export { default as Badge } from './lib/components/Badge.svelte';
export type {
  BadgeTone,
  BadgeAppearance,
  BadgeVariant,
  BadgeSize,
} from './lib/components/Badge.svelte';
export {
  typeBadgeVariant,
  typeBadgeTone,
  downloadStatusBadge,
  sourceBadge,
  libraryStatusBadge,
  dubbingStatusBadge,
  mediaKindBadge,
  systemStatusBadge,
} from './lib/utils/badge';
export type { BadgeSpec } from './lib/utils/badge';

export { default as Tag } from './lib/components/Tag.svelte';
export type { TagVariant, TagSize, TagAccent } from './lib/components/Tag.svelte';
export { default as TagInput } from './lib/components/TagInput.svelte';

export { default as SegmentedControl } from './lib/components/SegmentedControl.svelte';
export type { SegmentedOption } from './lib/components/SegmentedControl.svelte';

export { default as FilterPill } from './lib/components/FilterPill.svelte';
export type { FilterPillVariant } from './lib/components/FilterPill.svelte';

export { default as Switch } from './lib/components/Switch.svelte';
export { default as Checkbox } from './lib/components/Checkbox.svelte';
export { default as Radio } from './lib/components/Radio.svelte';

export { default as Modal } from './lib/components/Modal.svelte';
export type {
  ModalSize,
  ModalSurface,
  ModalPresentation,
} from './lib/components/Modal.svelte';
export { default as ConfirmDialog } from './lib/components/ConfirmDialog.svelte';
export type { ConfirmOption } from './lib/components/ConfirmDialog.svelte';
export { pushModal, popModal, isTopModal, modalDepth } from './lib/utils/modalStack';

export { default as Disclosure } from './lib/components/Disclosure.svelte';
export { navigateDisclosure } from './lib/utils/disclosure';

export { default as Breadcrumb } from './lib/components/Breadcrumb.svelte';
export type { BreadcrumbItem } from './lib/components/Breadcrumb.svelte';

export { default as ToastStack } from './lib/components/ToastStack.svelte';
export { toasts, createToastStore } from './lib/stores/toasts';
export type {
  Toast,
  ToastType,
  ToastPatch,
  ToastOptions,
  ToastHistoryItem,
} from './lib/stores/toasts';

export { default as ProgressBar } from './lib/components/ProgressBar.svelte';
export { default as EmptyState } from './lib/components/EmptyState.svelte';
export { default as ErrorState } from './lib/components/ErrorState.svelte';
export { default as SkeletonCard } from './lib/components/SkeletonCard.svelte';
export { default as Tooltip } from './lib/components/Tooltip.svelte';

export { default as MediaCard } from './lib/components/MediaCard.svelte';
export type { MediaCardAspect, MediaCardDensity } from './lib/components/MediaCard.svelte';
export { default as MediaShelf } from './lib/components/MediaShelf.svelte';
export { default as CuiTableCell } from './lib/components/CuiTableCell.svelte';
export type {
  CuiTableCellMenuItem,
  CuiTableCellTone,
} from './lib/components/CuiTableCell.svelte';

export { stripVietnameseDiacritics, normalizeTitle } from './lib/utils/text-utils';
