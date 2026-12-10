/*
 * Draws the 3D view with WebGL: the object lit from the front, the design
 * mapped onto the patch of wall where the engine says it sits, and nothing
 * behind it, so that the page shows through.
 *
 * It is written against the plain WebGL 1 interface and draws only when
 * asked: once for each turn of the object, not in a loop.
 */

import { multiply, perspective, rotationX, rotationY, translation } from "./matrix";
import type { Mesh } from "./mesh";

const VERTEX = `
attribute vec3 position;
attribute vec3 normal;
attribute vec2 uv;
attribute float kind;
uniform mat4 projection;
uniform mat4 model;
varying vec3 vNormal;
varying vec3 vPosition;
varying vec2 vUv;
varying float vKind;
void main() {
  vec4 placed = model * vec4(position, 1.0);
  vNormal = mat3(model) * normal;
  vPosition = placed.xyz;
  vUv = uv;
  vKind = kind;
  gl_Position = projection * placed;
}`;

const FRAGMENT = `
precision mediump float;
uniform sampler2D design;
uniform float hasDesign;
uniform vec3 untouched;
varying vec3 vNormal;
varying vec3 vPosition;
varying vec2 vUv;
varying float vKind;
void main() {
  vec3 base = untouched;
  float shine = 0.16;
  if (vKind < 0.5) {
    // The wall: the design where the design is, the bare material elsewhere.
    if (hasDesign > 0.5 && vUv.x >= 0.0 && vUv.x <= 1.0 && vUv.y >= 0.0 && vUv.y <= 1.0) base = texture2D(design, vUv).rgb;
  } else if (vKind < 1.5) {
    // The inside and the base, in shadow.
    base = untouched * 0.42;
    shine = 0.04;
  } else {
    // The handle.
    base = untouched * 0.88;
  }
  vec3 facing = normalize(vNormal);
  if (!gl_FrontFacing) facing = -facing;
  vec3 light = normalize(vec3(0.35, 0.55, 0.78));
  float lit = max(dot(facing, light), 0.0);
  float glint = pow(max(dot(reflect(-light, facing), normalize(-vPosition)), 0.0), 26.0) * shine;
  gl_FragColor = vec4(base * (0.4 + 0.66 * lit) + vec3(glint), 1.0);
}`;

export interface Pose {
  /** How far the object is turned about its axis, in radians: positive brings its left side to the front. */
  yaw: number;
  /** How far its top is tipped towards the viewer, in radians. */
  pitch: number;
}

export interface Renderer {
  setMesh(mesh: Mesh): void;
  /** The picture of the design, or null for none. */
  setDesign(picture: TexImageSource | null): void;
  /** The colour of the untouched material: red, green and blue from 0 to 255. */
  setUntouched(rgb: readonly [number, number, number]): void;
  /** Draws the object into a canvas of `width` by `height` pixels. */
  draw(pose: Pose, width: number, height: number): void;
  dispose(): void;
}

function compile(gl: WebGLRenderingContext, type: number, source: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error("the graphics driver gave no shader");
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(`a shader did not compile: ${gl.getShaderInfoLog(shader) ?? ""}`);
  return shader;
}

/** Sets a canvas's WebGL context up to draw the object. Throws if the graphics driver will not have it. */
export function createRenderer(gl: WebGLRenderingContext): Renderer {
  const program = gl.createProgram();
  if (!program) throw new Error("the graphics driver gave no program");
  const shaders = [compile(gl, gl.VERTEX_SHADER, VERTEX), compile(gl, gl.FRAGMENT_SHADER, FRAGMENT)];
  for (const shader of shaders) gl.attachShader(program, shader);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(`the shaders did not link: ${gl.getProgramInfoLog(program) ?? ""}`);
  gl.useProgram(program);

  const buffers = { position: gl.createBuffer(), normal: gl.createBuffer(), uv: gl.createBuffer(), kind: gl.createBuffer(), index: gl.createBuffer() };
  const texture = gl.createTexture();
  const uniform = (name: string) => gl.getUniformLocation(program, name);
  const attribute = (name: string, buffer: WebGLBuffer | null, size: number) => {
    const location = gl.getAttribLocation(program, name);
    if (location < 0) return;
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.enableVertexAttribArray(location);
    gl.vertexAttribPointer(location, size, gl.FLOAT, false, 0, 0);
  };

  let count = 0;
  let reach = 1;
  gl.enable(gl.DEPTH_TEST);
  gl.clearColor(0, 0, 0, 0);
  gl.uniform1i(uniform("design"), 0);
  gl.uniform1f(uniform("hasDesign"), 0);
  gl.uniform3f(uniform("untouched"), 0.5, 0.5, 0.5);

  return {
    setMesh(mesh) {
      const fill = (buffer: WebGLBuffer | null, data: Float32Array) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
        gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
      };
      fill(buffers.position, mesh.positions);
      fill(buffers.normal, mesh.normals);
      fill(buffers.uv, mesh.uvs);
      fill(buffers.kind, mesh.kinds);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buffers.index);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, mesh.indices, gl.STATIC_DRAW);
      attribute("position", buffers.position, 3);
      attribute("normal", buffers.normal, 3);
      attribute("uv", buffers.uv, 2);
      attribute("kind", buffers.kind, 1);
      count = mesh.indices.length;
      reach = mesh.reach;
    },
    setDesign(picture) {
      gl.uniform1f(uniform("hasDesign"), picture ? 1 : 0);
      if (!picture) return;
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
      // A picture of any size: no smaller copies, and no wrapping round at its edges.
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    },
    setUntouched(rgb) {
      gl.uniform3f(uniform("untouched"), rgb[0] / 255, rgb[1] / 255, rgb[2] / 255);
    },
    draw(pose, width, height) {
      gl.viewport(0, 0, width, height);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      if (count === 0 || width <= 0 || height <= 0) return;
      // Far enough back that the whole object is in view however it is turned.
      const field = (30 * Math.PI) / 180;
      const aspect = width / height;
      const fits = Math.min(1, aspect);
      const distance = (reach / Math.sin(field / 2) / fits) * 1.04;
      const model = multiply(translation(0, 0, -distance), multiply(rotationX(pose.pitch), rotationY(pose.yaw)));
      gl.uniformMatrix4fv(uniform("projection"), false, new Float32Array(perspective(field, aspect, distance - reach * 1.5, distance + reach * 1.5)));
      gl.uniformMatrix4fv(uniform("model"), false, new Float32Array(model));
      gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0);
    },
    dispose() {
      for (const buffer of Object.values(buffers)) gl.deleteBuffer(buffer);
      gl.deleteTexture(texture);
      for (const shader of shaders) gl.deleteShader(shader);
      gl.deleteProgram(program);
    },
  };
}
