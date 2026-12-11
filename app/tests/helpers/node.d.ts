/*
 * The few functions of Node's that the tests use: two of zlib for the PNG
 * reader, and one of fs for reading docs/app-commands.md. The project has
 * no type definitions for Node, and these do not justify adding a
 * dependency for them.
 */
declare module "node:zlib" {
  /** The CRC-32 checksum of `data`. */
  export function crc32(data: Uint8Array): number;
  /** Decompresses a zlib stream. */
  export function inflateSync(data: Uint8Array): Uint8Array;
}

declare module "node:fs" {
  /** The whole of a text file. */
  export function readFileSync(path: string, encoding: "utf8"): string;
}
