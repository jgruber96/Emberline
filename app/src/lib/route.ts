/*
 * Where in the app the owner is. The app is one page; a screen is the part
 * of its address after the `#`, which changes without the page going
 * anywhere (src/lib/stay.ts lets the app move about within itself).
 */

import { useSyncExternalStore } from "react";

/** The steps of a job, in order. */
export const JOB_STEPS = ["source", "material", "adjust", "preview", "export"] as const;
export type JobStep = (typeof JOB_STEPS)[number];

export type Route = { screen: "job"; step: JobStep } | { screen: "calibration" } | { screen: "logbook" } | { screen: "settings" } | { screen: "checklist" };

export const HOME: Route = { screen: "job", step: "source" };

/** The address of a screen: what follows the page's own address. */
export function routeHash(route: Route): string {
  return route.screen === "job" ? `#/job/${route.step}` : `#/${route.screen}`;
}

/** The screen an address names; anything unknown is the start of a job. */
export function parseRoute(hash: string): Route {
  const [screen, part] = hash.replace(/^#\/?/, "").split("/");
  if (screen === "job") return { screen: "job", step: JOB_STEPS.find((step) => step === part) ?? "source" };
  if (screen === "calibration" || screen === "logbook" || screen === "settings" || screen === "checklist") return { screen };
  return HOME;
}

export function navigate(route: Route): void {
  const hash = routeHash(route);
  if (location.hash !== hash) location.hash = hash;
}

const subscribe = (listener: () => void): (() => void) => {
  addEventListener("hashchange", listener);
  return () => removeEventListener("hashchange", listener);
};

/** The address as it stands, as text: the same text for the same screen, so that nothing is drawn again for no reason. */
const current = (): string => location.hash;

export function useRoute(): Route {
  const hash = useSyncExternalStore(subscribe, current, current);
  return parseRoute(hash);
}
