/*
 * Keeps the page on the app.
 *
 * The app is one page and never goes anywhere else. Should something in it
 * ever try to (a stray link, a mistake in the code), this cancels the
 * navigation before it begins: nothing is asked of the other address, and
 * the interface stays as it was.
 *
 * It is the first of three guards on where the window goes, and the only
 * one that acts before a request exists. The app also refuses a foreign page
 * from outside, and on Windows whatever the web view sends through its proxy
 * arrives nowhere: see src-tauri/src/lib.rs.
 * Decision 17 in docs/decisions.md says why this one comes first: a refusal
 * from outside is too late to keep the request in, and on a PC where an
 * overlay tool has hooked itself into the web view it has been seen to end
 * the web view.
 */

/** The part of a navigation event (the browser's Navigation API) used here. */
interface NavigateEventLike extends Event {
  readonly destination: { readonly url: string };
}

/** The part of `window.navigation` used here. */
export interface NavigationLike {
  addEventListener(type: "navigate", listener: (event: NavigateEventLike) => void): void;
}

/** Whether going to `url` would leave `home`, the origin the app is served from. */
export function leavesTheApp(url: string, home: string): boolean {
  try {
    return new URL(url).origin !== home;
  } catch {
    // Not an address at all: not the app, whatever it is.
    return true;
  }
}

/**
 * Cancels every navigation that would leave the app, from now on. Returns
 * false if the web view has no Navigation API to do it with, in which case
 * the app's own refusal is what remains.
 */
export function stayOnTheApp(
  navigation: NavigationLike | undefined = (window as { navigation?: NavigationLike }).navigation,
  home: string = location.origin,
): boolean {
  if (!navigation) return false;
  navigation.addEventListener("navigate", (event) => {
    if (leavesTheApp(event.destination.url, home)) event.preventDefault();
  });
  return true;
}

/** The part of a drag event used here. */
interface DragEventLike extends Event {
  readonly dataTransfer: { dropEffect: string } | null;
}

/**
 * Keeps a file dropped on the page from being loaded as a page, which is
 * what a browser does with a file dropped on a page that does not take it.
 * In the app a drop never reaches the page: Tauri hears it from the system
 * on the Rust side (src-tauri/src/dropped.rs), which opens a picture through
 * `source_open`, and WebView2 is told to take no drop from outside. This is
 * a backstop for a drop that reaches the page all the same: it is taken
 * here and nothing is done with it. No way was found to make the app's web
 * view load a dropped file even without it (decision 30), so it is held to
 * its job by tests/stay.test.ts alone.
 */
export function refuseDrops(target: Pick<EventTarget, "addEventListener"> = window): void {
  const refuse = (event: Event): void => {
    event.preventDefault();
    const transfer = (event as DragEventLike).dataTransfer;
    if (transfer) transfer.dropEffect = "none";
  };
  target.addEventListener("dragover", refuse);
  target.addEventListener("drop", refuse);
}
