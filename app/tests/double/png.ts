/*
 * The test double: pictures as PNG.
 *
 * The real engine hands the interface PNG files in base64. So does the
 * stand-in, which draws its pictures as plain arrays of numbers and wraps
 * them here. The file is written without compression: it is larger than it
 * need be and correct, which is all a stand-in asks.
 */

import type { Picture } from "../../src/lib/engine-types";

/** Pixel values, row by row: one byte a pixel for grey, three for colour, four for colour that can be clear. */
export interface Pixels {
  width: number;
  height: number;
  channels: 1 | 3 | 4;
  data: Uint8Array;
}

export const pixels = (width: number, height: number, channels: 1 | 3 | 4): Pixels => ({ width, height, channels, data: new Uint8Array(width * height * channels) });

const crcTable = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Uint8Array, from: number, to: number): number {
  let c = 0xffffffff;
  for (let i = from; i < to; i++) c = crcTable[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function adler32(bytes: Uint8Array): number {
  let a = 1;
  let b = 0;
  for (let i = 0; i < bytes.length; ) {
    // The sums are reduced often enough never to leave 32 bits.
    const end = Math.min(i + 3800, bytes.length);
    for (; i < end; i++) {
      a += bytes[i];
      b += a;
    }
    a %= 65521;
    b %= 65521;
  }
  return ((b << 16) | a) >>> 0;
}

/** The bytes of a PNG file holding `image`. */
export function encodePng(image: Pixels): Uint8Array {
  const { width, height, channels, data } = image;
  const stride = width * channels;

  // The picture as PNG wants it: each row with a filter byte in front.
  const raw = new Uint8Array((stride + 1) * height);
  for (let y = 0; y < height; y++) raw.set(data.subarray(y * stride, (y + 1) * stride), y * (stride + 1) + 1);

  // A zlib stream of stored blocks, at most 65535 bytes each.
  const blocks = Math.max(1, Math.ceil(raw.length / 65535));
  const zlib = new Uint8Array(2 + raw.length + blocks * 5 + 4);
  let at = 0;
  zlib[at++] = 0x78;
  zlib[at++] = 0x01;
  for (let block = 0; block < blocks; block++) {
    const from = block * 65535;
    const length = Math.min(65535, raw.length - from);
    zlib[at++] = block === blocks - 1 ? 1 : 0;
    zlib[at++] = length & 0xff;
    zlib[at++] = length >>> 8;
    zlib[at++] = ~length & 0xff;
    zlib[at++] = (~length >>> 8) & 0xff;
    zlib.set(raw.subarray(from, from + length), at);
    at += length;
  }
  const sum = adler32(raw);
  zlib[at++] = sum >>> 24;
  zlib[at++] = (sum >>> 16) & 0xff;
  zlib[at++] = (sum >>> 8) & 0xff;
  zlib[at++] = sum & 0xff;

  const file = new Uint8Array(8 + (12 + 13) + (12 + zlib.length) + 12);
  file.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  let end = 8;
  const chunk = (type: string, body: Uint8Array) => {
    const view = new DataView(file.buffer);
    view.setUint32(end, body.length);
    for (let i = 0; i < 4; i++) file[end + 4 + i] = type.charCodeAt(i);
    file.set(body, end + 8);
    view.setUint32(end + 8 + body.length, crc32(file, end + 4, end + 8 + body.length));
    end += 12 + body.length;
  };
  const header = new Uint8Array(13);
  const headerView = new DataView(header.buffer);
  headerView.setUint32(0, width);
  headerView.setUint32(4, height);
  header[8] = 8;
  header[9] = channels === 1 ? 0 : channels === 3 ? 2 : 6;
  chunk("IHDR", header);
  chunk("IDAT", zlib);
  chunk("IEND", new Uint8Array(0));
  return file;
}

/** Bytes as base64. */
export function base64(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(binary);
}

/** `image` as the picture the engine would hand over. */
export const toPicture = (image: Pixels): Picture => ({ size_px: { width: image.width, height: image.height }, png: base64(encodePng(image)) });
