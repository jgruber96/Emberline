/*
 * Runs before every test file. Each test starts as a first run of the app:
 * nothing remembered by the page or by the stand-in engine.
 */
import { beforeEach } from "vitest";
import { standIn } from "../src/mock";

// Tells React that `act` is in use, so it does not warn.
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

// The test environment has no canvas. Asked for one, it prints a notice and
// answers null; this answers null without the notice. A test that wants a
// drawing surface puts its own in place.
HTMLCanvasElement.prototype.getContext = (() => null) as typeof HTMLCanvasElement.prototype.getContext;

beforeEach(() => {
  localStorage.clear();
  standIn.reset();
});
