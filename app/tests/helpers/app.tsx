/*
 * Shows the app in the test page and works it as a person would: by what is
 * written on its buttons and beside its fields.
 */
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import { appStore } from "../../src/state/app";

let container: HTMLDivElement | null = null;
let root: Root | null = null;

/** Lets effects, timers and the engine's answers run their course. */
export async function settle(rounds = 8): Promise<void> {
  for (let round = 0; round < rounds; round++) {
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
  }
}

/** Starts the app at an address, as if it had been opened there. */
export async function show(hash = "#/job/source"): Promise<HTMLDivElement> {
  location.hash = hash;
  // Nothing is loaded yet, whatever an app shown before this one had.
  appStore.set({ status: "loading" });
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
  await act(async () => {
    root?.render(<App />);
  });
  await settle();
  return container;
}

export function close(): void {
  act(() => root?.unmount());
  container?.remove();
  container = null;
  root = null;
}

/** The page: the app and any dialog over it. */
export const page = (): HTMLElement => container as HTMLElement;

export const all = <T extends Element = HTMLElement>(selector: string): T[] => [...page().querySelectorAll<T>(selector)];

export const text = (selector: string): string | null => page().querySelector(selector)?.textContent ?? null;

/** Everything the page says, in one line. */
export const says = (): string => (page().textContent ?? "").replace(/\s+/g, " ");

/** The button a person would mean by `label`: one that reads exactly so, is called so, or begins so. */
export function button(label: string, within: ParentNode = page()): HTMLButtonElement {
  const buttons = [...within.querySelectorAll<HTMLButtonElement>("button")];
  /** What a button is called: its own words, its label, or the words of what labels it. */
  const names = (each: HTMLButtonElement): string[] => {
    const labelledBy = each.getAttribute("aria-labelledby");
    return [each.textContent?.trim(), each.getAttribute("aria-label"), each.querySelector(".nav-label")?.textContent, labelledBy ? document.getElementById(labelledBy)?.textContent : null].filter((name): name is string => Boolean(name));
  };
  const found = buttons.find((each) => names(each).includes(label)) ?? buttons.find((each) => each.textContent?.trim().startsWith(label));
  if (!found) throw new Error(`no button "${label}" among: ${buttons.map((each) => each.textContent?.trim() || each.getAttribute("aria-label")).join(" | ")}`);
  return found;
}

export async function click(target: string | Element, within?: ParentNode): Promise<void> {
  const element = typeof target === "string" ? button(target, within) : target;
  await act(async () => {
    (element as HTMLElement).click();
  });
  await settle();
}

/** Ticks, or unticks, the box labelled `label`. */
export async function tick(label: string, within: ParentNode = page()): Promise<void> {
  const boxes = [...within.querySelectorAll<HTMLLabelElement>("label.check")];
  const found = boxes.find((each) => each.textContent?.trim() === label)?.querySelector("input");
  if (!found) throw new Error(`no box "${label}" among: ${boxes.map((each) => each.textContent?.trim()).join(" | ")}`);
  await click(found);
}

/** The control of the field labelled `label`. */
export function field<T extends HTMLElement = HTMLInputElement>(label: string, within: ParentNode = page()): T {
  const fields = [...within.querySelectorAll<HTMLElement>("label.field")];
  const found = fields.find((each) => each.querySelector(".field-label")?.firstChild?.textContent?.trim() === label) ?? fields.find((each) => each.querySelector(".field-label")?.textContent?.trim().startsWith(label));
  const control = found?.querySelector<T>("input, textarea, select");
  if (!control) throw new Error(`no field "${label}" among: ${fields.map((each) => each.querySelector(".field-label")?.textContent?.trim()).join(" | ")}`);
  return control;
}

/** What is written under a field: its problem, or its hint. */
export const under = (label: string): string => field(label).closest("label")?.querySelector(".field-problem, .field-hint")?.textContent ?? "";

/** Types `value` into a field, or picks it in a list. */
export async function fill(label: string | HTMLElement, value: string | number, within?: ParentNode): Promise<void> {
  const control = typeof label === "string" ? field<HTMLInputElement>(label, within) : (label as HTMLInputElement);
  const prototype = control instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : control instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  await act(async () => {
    Object.getOwnPropertyDescriptor(prototype, "value")?.set?.call(control, String(value));
    control.dispatchEvent(new Event(control instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
  });
  await settle();
}

/** Goes to another screen by its address. */
export async function go(hash: string): Promise<void> {
  await act(async () => {
    location.hash = hash;
  });
  await settle();
}
