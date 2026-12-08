/*
 * The engine, as the interface sees it: one typed function per Tauri command.
 *
 * The interface never reimplements engine logic; anything it needs to know or
 * do goes through a command (brief section 6). Values cross as JSON with the
 * engine's own snake_case names, so a name means the same thing in Rust, in a
 * saved file and here.
 */

import { invoke } from "@tauri-apps/api/core";

/** What `app_info` returns. */
export interface AppInfo {
  /** The product's display name. */
  name: string;
  /** The app's version. */
  version: string;
  /** The engine's version. */
  engine_version: string;
}

/** Names and versions, from the engine. */
export const appInfo = (): Promise<AppInfo> => invoke<AppInfo>("app_info");
