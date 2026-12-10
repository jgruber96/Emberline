/*
 * The two functions of Node's zlib that the tests' PNG reader uses. The
 * project has no type definitions for Node, and these two do not justify
 * adding a dependency for them.
 */
declare module "node:zlib" {
  /** The CRC-32 checksum of `data`. */
  export function crc32(data: Uint8Array): number;
  /** Decompresses a zlib stream. */
  export function inflateSync(data: Uint8Array): Uint8Array;
}
