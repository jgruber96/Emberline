/*
 * Which platform the app runs on, from the web view's user agent. Emberline
 * is a desktop app: Windows first, macOS second.
 */

const ua = navigator.userAgent;

/** macOS: the native title bar is see-through and the traffic lights float over the toolbar. */
export const isMacOS = ua.includes("Mac");

/** Windows: the window has no native frame, so the app draws its own. */
export const isWindows = ua.includes("Windows");
