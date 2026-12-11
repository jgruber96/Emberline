import { describe, expect, it } from "vitest";
import { leavesTheApp, refuseDrops, stayOnTheApp, type NavigationLike } from "../src/lib/stay";

const HOME = "http://tauri.localhost";

/** A stand-in for `window.navigation`, which the test environment does not have. */
function fakeNavigation() {
  const target = new EventTarget();
  const navigation = target as unknown as NavigationLike;
  /** Announces a navigation to `url` as the browser would, and says whether it was cancelled. */
  const attempt = (url: string, { cancelable = true } = {}) => {
    const event = Object.assign(new Event("navigate", { cancelable }), { destination: { url } });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  return { navigation, attempt };
}

describe("staying on the app", () => {
  it("knows the app's own addresses from all others", () => {
    expect(leavesTheApp("http://tauri.localhost/", HOME)).toBe(false);
    expect(leavesTheApp("http://tauri.localhost/settings?tab=2#top", HOME)).toBe(false);
    expect(leavesTheApp("https://tauri.localhost/", HOME)).toBe(true);
    expect(leavesTheApp("http://tauri.localhost:8080/", HOME)).toBe(true);
    expect(leavesTheApp("http://localhost/", HOME)).toBe(true);
    expect(leavesTheApp("http://127.0.0.1:1430/", HOME)).toBe(true);
    expect(leavesTheApp("https://example.com/", HOME)).toBe(true);
    expect(leavesTheApp("file:///C:/Windows/win.ini", HOME)).toBe(true);
    expect(leavesTheApp("about:blank", HOME)).toBe(true);
    expect(leavesTheApp("data:text/html,<p>hello", HOME)).toBe(true);
    expect(leavesTheApp("not an address", HOME)).toBe(true);
  });

  it("cancels a navigation that would leave", () => {
    const { navigation, attempt } = fakeNavigation();
    expect(stayOnTheApp(navigation, HOME)).toBe(true);
    expect(attempt("https://example.com/")).toBe(true);
    expect(attempt("http://127.0.0.1:8080/")).toBe(true);
    expect(attempt("not an address")).toBe(true);
  });

  it("lets the app move about within itself", () => {
    const { navigation, attempt } = fakeNavigation();
    stayOnTheApp(navigation, HOME);
    expect(attempt("http://tauri.localhost/")).toBe(false);
    expect(attempt("http://tauri.localhost/#calibration")).toBe(false);
  });

  it("does nothing until it is asked to", () => {
    const { attempt } = fakeNavigation();
    expect(attempt("https://example.com/")).toBe(false);
  });

  it("is not thrown by a navigation that cannot be cancelled", () => {
    const { navigation, attempt } = fakeNavigation();
    stayOnTheApp(navigation, HOME);
    expect(attempt("https://example.com/", { cancelable: false })).toBe(false);
  });

  it("says so when the web view cannot do it", () => {
    expect(stayOnTheApp(undefined, HOME)).toBe(false);
  });

  it("takes the page's own address as home by default", () => {
    const { navigation, attempt } = fakeNavigation();
    stayOnTheApp(navigation);
    expect(attempt(`${location.origin}/somewhere`)).toBe(false);
    expect(attempt("https://example.com/")).toBe(true);
  });
});

describe("a file dropped on the page", () => {
  /** A drag event as the web view sends one, with what it carries. */
  const drag = (type: string) => Object.assign(new Event(type, { cancelable: true }), { dataTransfer: { dropEffect: "copy" } });

  it("is taken by the page, so the web view does not load it as a page", () => {
    const target = new EventTarget();
    refuseDrops(target);
    for (const type of ["dragover", "drop"]) {
      const event = drag(type);
      target.dispatchEvent(event);
      expect(event.defaultPrevented, type).toBe(true);
      expect(event.dataTransfer.dropEffect, type).toBe("none");
    }
  });

  it("is refused by the page itself, from the moment it starts", async () => {
    const main = await import.meta.glob("../src/main.tsx", { query: "?raw", import: "default" })["../src/main.tsx"]();
    expect(main).toMatch(/stayOnTheApp\(\);\s*refuseDrops\(\);/);
  });
});
