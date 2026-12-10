/*
 * The shape the 3D view draws, built from the engine's description of the
 * object (`Scene`): its outline turned round its axis, with a lip, an inside
 * and a base, and a handle where there is one.
 *
 * Nothing here knows how a design is fitted to an object. The engine says
 * where the design's edges are at a few heights, in degrees round from the
 * front; between those heights the edges are taken to run straight, and
 * every point of the wall is given its place in the design from them.
 */

import type { Scene } from "../../lib/engine";

/** What a point of the shape is part of, which decides how it is coloured. */
export const WALL = 0;
export const INSIDE = 1;
export const HANDLE = 2;

export interface Mesh {
  /** x, y, z of each point, in millimetres: y up, the front towards +z, the object centred on the origin. */
  positions: Float32Array;
  /** The way each point's surface faces. */
  normals: Float32Array;
  /** Where each point lies in the design: 0 to 1 across and down; outside that it is not in the design. */
  uvs: Float32Array;
  /** `WALL`, `INSIDE` or `HANDLE` for each point. */
  kinds: Float32Array;
  /** The triangles, three points each. */
  indices: Uint16Array;
  /** The radius of a ball about the origin that holds the whole shape. */
  reach: number;
}

const RADIANS = Math.PI / 180;

/** The value at `z` of something given at a few heights, taken to run straight between them and level beyond them. */
function at(rows: readonly { z_mm: number }[], value: (index: number) => number, z: number): number {
  if (rows.length === 0) return 0;
  if (z <= rows[0].z_mm) return value(0);
  for (let i = 1; i < rows.length; i++) {
    if (z <= rows[i].z_mm) {
      const span = rows[i].z_mm - rows[i - 1].z_mm;
      const t = span <= 0 ? 0 : (z - rows[i - 1].z_mm) / span;
      return value(i - 1) + (value(i) - value(i - 1)) * t;
    }
  }
  return value(rows.length - 1);
}

/** Builds the shape. `around` is how many flat faces make up a turn. */
export function buildMesh(scene: Scene, around = 96): Mesh {
  const positions: number[] = [];
  const normals: number[] = [];
  const uvs: number[] = [];
  const kinds: number[] = [];
  const indices: number[] = [];

  const profile = scene.profile;
  const top = profile[0]?.z_mm ?? 0;
  const bottom = profile[profile.length - 1]?.z_mm ?? 0;
  const height = Math.max(bottom - top, 1e-6);
  const middle = (top + bottom) / 2;
  const radiusAt = (z: number) => at(profile, (index) => profile[index].radius_mm, z);

  const design = scene.design;
  const designTop = design[0]?.z_mm ?? 0;
  const designBottom = design[design.length - 1]?.z_mm ?? 0;
  const point = (x: number, y: number, z: number, nx: number, ny: number, nz: number, u: number, v: number, kind: number): number => {
    positions.push(x, y, z);
    const length = Math.hypot(nx, ny, nz) || 1;
    normals.push(nx / length, ny / length, nz / length);
    uvs.push(u, v);
    kinds.push(kind);
    return positions.length / 3 - 1;
  };
  /** Joins two rings of `around + 1` points each into a band of triangles. */
  const band = (upper: number, lower: number) => {
    for (let i = 0; i < around; i++) {
      indices.push(upper + i, lower + i, upper + i + 1, upper + i + 1, lower + i, lower + i + 1);
    }
  };

  // The heights at which the wall has a ring of points: evenly down the
  // object, and at every height the outline or the design changes at.
  const heights = new Set<number>();
  const rings = 28;
  for (let i = 0; i <= rings; i++) heights.add(top + (height * i) / rings);
  for (const row of profile) heights.add(row.z_mm);
  for (const row of design) if (row.z_mm > top && row.z_mm < bottom) heights.add(row.z_mm);
  const levels = [...heights].sort((a, b) => a - b);

  // The wall.
  let previous = -1;
  for (const z of levels) {
    const radius = radiusAt(z);
    // How fast the radius grows going down, which tips the surface.
    const slope = (radiusAt(Math.min(bottom, z + height / 200)) - radiusAt(Math.max(top, z - height / 200))) / (height / 100);
    const start = at(design, (index) => design[index].start_deg, z);
    const end = at(design, (index) => design[index].end_deg, z);
    const v = designBottom > designTop ? (z - designTop) / (designBottom - designTop) : -1;
    const ring = positions.length / 3;
    for (let i = 0; i <= around; i++) {
      const degrees = -180 + (360 * i) / around;
      const angle = degrees * RADIANS;
      const u = end > start ? (degrees - start) / (end - start) : -1;
      point(radius * Math.sin(angle), middle - z, radius * Math.cos(angle), Math.sin(angle), slope, Math.cos(angle), u, v, WALL);
    }
    if (previous >= 0) band(previous, ring);
    previous = ring;
  }

  // The lip, the inside and its floor: an open top, as a tumbler has.
  const rim = radiusAt(top);
  const inner = rim * 0.93;
  const depth = Math.min(height * 0.6, Math.max(rim * 1.2, height * 0.25));
  const circle = (radius: number, z: number, nx: (angle: number) => [number, number, number]): number => {
    const ring = positions.length / 3;
    for (let i = 0; i <= around; i++) {
      const angle = (-180 + (360 * i) / around) * RADIANS;
      const [x, y, zz] = nx(angle);
      point(radius * Math.sin(angle), middle - z, radius * Math.cos(angle), x, y, zz, -1, -1, INSIDE);
    }
    return ring;
  };
  const up = (): [number, number, number] => [0, 1, 0];
  const inward = (angle: number): [number, number, number] => [-Math.sin(angle), 0, -Math.cos(angle)];
  band(circle(rim, top, up), circle(inner, top, up));
  band(circle(inner, top, inward), circle(inner * 0.97, top + depth, inward));
  band(circle(inner * 0.97, top + depth, up), circle(0, top + depth, up));
  // The base.
  const down = (): [number, number, number] => [0, -1, 0];
  band(circle(radiusAt(bottom), bottom, down), circle(0, bottom, down));

  // The handle: a round bar that leaves the wall, bows outwards and comes back.
  let reach = Math.hypot(height / 2, Math.max(...profile.map((row) => row.radius_mm), 0));
  if (scene.handle) {
    const centre = ((scene.handle.start_deg + scene.handle.end_deg) / 2) * RADIANS;
    const upper = top + height * 0.2;
    const lower = top + height * 0.72;
    const wallAt = (z: number) => radiusAt(z);
    const span = Math.abs(scene.handle.end_deg - scene.handle.start_deg) * RADIANS * wallAt((upper + lower) / 2);
    const thick = Math.max(2, Math.min(span / 2, height * 0.05));
    const bow = (lower - upper) * 0.42;
    const steps = 20;
    const sides = 8;
    const outward: [number, number] = [Math.sin(centre), Math.cos(centre)];
    const sideways: [number, number] = [Math.cos(centre), -Math.sin(centre)];
    let before = -1;
    for (let step = 0; step <= steps; step++) {
      const t = (step / steps) * Math.PI;
      const z = (upper + lower) / 2 - ((lower - upper) / 2) * Math.cos(t);
      const out = wallAt(z) - thick * 0.4 + bow * Math.sin(t);
      // The way the bar runs here, in the plane through the axis: (outwards, down).
      const tangent: [number, number] = [bow * Math.cos(t), ((lower - upper) / 2) * Math.sin(t)];
      const length = Math.hypot(tangent[0], tangent[1]) || 1;
      // Square to it in that plane.
      const across: [number, number] = [tangent[1] / length, -tangent[0] / length];
      const ring = positions.length / 3;
      for (let side = 0; side <= sides; side++) {
        const turn = (side / sides) * Math.PI * 2;
        const a = Math.cos(turn);
        const b = Math.sin(turn);
        // Out from the bar's middle: partly in the plane through the axis, partly sideways.
        const radial = across[0] * a;
        const vertical = across[1] * a;
        const nx = outward[0] * radial + sideways[0] * b;
        const nz = outward[1] * radial + sideways[1] * b;
        const ny = -vertical;
        point(outward[0] * out + nx * thick, middle - z + ny * thick, outward[1] * out + nz * thick, nx, ny, nz, -1, -1, HANDLE);
      }
      if (before >= 0) {
        for (let side = 0; side < sides; side++) indices.push(before + side, ring + side, before + side + 1, before + side + 1, ring + side, ring + side + 1);
      }
      before = ring;
      reach = Math.max(reach, Math.hypot(out + thick, middle - z));
    }
  }

  return { positions: new Float32Array(positions), normals: new Float32Array(normals), uvs: new Float32Array(uvs), kinds: new Float32Array(kinds), indices: new Uint16Array(indices), reach };
}
