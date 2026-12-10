/*
 * Getting a job under way, as a person would, for the tests of its later steps.
 */
import { button, click, page, show } from "./app";

/** The dialog over the window, if one is open. */
export const dialog = (): HTMLElement => page().querySelector(".modal") as HTMLElement;

export const sidebar = (): HTMLElement => page().querySelector(".sidebar") as HTMLElement;

/** Picks a kind of source, and for a picture the sample file whose name is given. */
export async function start(kind: string, file?: string): Promise<void> {
  await click(button(kind, page().querySelector(".kind-cards") as HTMLElement));
  if (file === undefined) return;
  await click("Choose a picture…");
  await click(button(file, dialog()));
}

/** Picks a material from the list by its name. */
export const material = (name: string): Promise<void> => click(button(name, page().querySelector('[aria-label="Materials"]') as HTMLElement));

/** A job from `file` (or from text without one) on `on`, opened at the Adjust step. */
export async function adjusting(kind: string, file: string | undefined, on = "Wood"): Promise<void> {
  await show();
  await start(kind, file);
  await click("Next: material and object");
  await material(on);
  await click("Next: adjust");
}
