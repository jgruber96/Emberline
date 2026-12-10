/*
 * How long the interface waits before asking the engine again while the
 * owner is still typing or dragging. Tests set these to zero.
 */
export const timing = {
  /** Before a changed draft or profile is checked. */
  check: 120,
  /** Before a changed view or draft is drawn again. */
  preview: 90,
};
