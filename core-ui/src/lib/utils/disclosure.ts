/**
 * Keyboard navigation helper for grouped Disclosure triggers (ArrowUp/Down/Home/End).
 */
export function navigateDisclosure(event: KeyboardEvent & { currentTarget: HTMLButtonElement }) {
  if (!['ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)) return;
  const group = event.currentTarget.closest('[data-disclosure-group], .u044-group');
  if (!group) return;
  const items = [
    ...group.querySelectorAll<HTMLButtonElement>('[data-disclosure-trigger], .u044-q'),
  ].filter(
    (button) =>
      button.closest('[data-disclosure-group], .u044-group, [data-disclosure-body], .u044-body') ===
      group,
  );
  const i = items.indexOf(event.currentTarget);
  if (i < 0) return;
  const n =
    event.key === 'ArrowDown'
      ? i + 1
      : event.key === 'ArrowUp'
        ? i - 1
        : event.key === 'Home'
          ? 0
          : items.length - 1;
  event.preventDefault();
  items[(n + items.length) % items.length].focus();
}
