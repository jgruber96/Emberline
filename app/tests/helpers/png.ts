import { crc32, inflateSync } from "node:zlib";
import type { Picture } from "../../src/lib/engine-types";

/** A PNG read back: its size, its channels, and its pixel values row by row. */
export interface Decoded {
  width: number;
  height: number;
  channels: number;
  data: Uint8Array;
}

/**
 * Reads a picture the way any PNG reader would: by the file's own chunks and
 * checksums, with Node's zlib. It shares nothing with the code that wrote
 * the file, so it would notice a file that only its writer could read.
 */
export function decode(picture: Picture): Decoded {
  const bytes = Uint8Array.from(atob(picture.png), (character) => character.charCodeAt(0));
  const signature = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
  if (!signature.every((byte, index) => bytes[index] === byte)) throw new Error("not a PNG");
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let width = 0;
  let height = 0;
  let channels = 0;
  const compressed: Uint8Array[] = [];
  let ended = false;
  for (let at = 8; at < bytes.length; ) {
    const length = view.getUint32(at);
    const type = String.fromCharCode(...bytes.subarray(at + 4, at + 8));
    const body = bytes.subarray(at + 8, at + 8 + length);
    if (crc32(bytes.subarray(at + 4, at + 8 + length)) !== view.getUint32(at + 8 + length)) throw new Error(`the checksum of ${type} is wrong`);
    if (type === "IHDR") {
      width = view.getUint32(at + 8);
      height = view.getUint32(at + 12);
      if (body[8] !== 8) throw new Error("not 8 bits a channel");
      channels = body[9] === 0 ? 1 : body[9] === 2 ? 3 : 0;
      if (channels === 0) throw new Error(`colour type ${body[9]}`);
    } else if (type === "IDAT") compressed.push(body);
    else if (type === "IEND") ended = true;
    at += 12 + length;
  }
  if (!ended) throw new Error("no IEND");
  const joined = new Uint8Array(compressed.reduce((sum, part) => sum + part.length, 0));
  let filled = 0;
  for (const part of compressed) {
    joined.set(part, filled);
    filled += part.length;
  }
  const raw = inflateSync(joined);
  const stride = width * channels;
  if (raw.length !== (stride + 1) * height) throw new Error("the picture is not the size its header says");
  const data = new Uint8Array(stride * height);
  for (let y = 0; y < height; y++) {
    if (raw[y * (stride + 1)] !== 0) throw new Error("a filter this reader does not undo");
    data.set(raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)), y * stride);
  }
  return { width, height, channels, data };
}

/** The mean of a picture's values, 0 to 255. */
export const mean = (picture: Decoded): number => picture.data.reduce((sum, value) => sum + value, 0) / picture.data.length;

/** The smallest of a picture's values. */
export const least = (picture: Decoded): number => picture.data.reduce((low, value) => Math.min(low, value), 255);

/** The largest of a picture's values. */
export const most = (picture: Decoded): number => picture.data.reduce((high, value) => Math.max(high, value), 0);

/** How many different values a picture has. */
export const distinct = (picture: Decoded): number => new Set(picture.data).size;
