/**
 * A cord of six threads that comes apart. Adapted from React Bits "Threads" (TS + Tailwind),
 * https://reactbits.dev, commit 9dccc7e0. MIT + Commons Clause: see LICENSE.md in this folder.
 *
 * Kept: the instanced ribbon lines, Perlin noise, per-strand split and fray, resizing, and
 * stopping while hidden or off screen.
 * Changed: the strands are twisted into a cord where they're closed and run to six places
 * where they're open. Real progress decides where that is. Six colours replace two, light
 * adds up by `MAX` so no second pass is needed, and the WebGL context is given back at the end.
 */
import { useEffect, useRef } from 'react';

export interface UnravelProps {
  /** Where each source's thread runs once it's free, in pixels from the top. */
  targets: number[];
  /** CSS colours for each source. */
  colors: string[];
  /** When this changes, colours that are CSS variables, and `--shade`, are looked up again. */
  theme?: string;
  /** The cord before it's dyed. */
  plain: string;
  /** How far it has come apart from the left, 0 to 1 across the width. */
  front?: number;
  /** A stretch that's open on its own: from, to, and how far open. */
  opening?: [number, number, number];
  /** How far the right end is frayed, 0 to 1. */
  tail?: number;
  /** How slack the whole cord is, 0 to 1. */
  slack?: number;
  /** Free threads fade away as waveforms take their place. */
  vanish?: boolean;
  /** Middle of the cord, in pixels from the top. */
  center: number;
  radius?: number;
  strands?: number;
  /** Draws one still frame. */
  still?: boolean;
  /** Told where the front and the opening really are, on every frame. */
  onFrame?: (front: number, opening: number[]) => void;
  className?: string;
}

const VERTEX = `#version 300 es
precision highp float;
in vec2 aPoint;
uniform float uTime;
uniform vec2 uSize;
uniform float uCount;
uniform float uTargets[6];
uniform vec3 uColors[6];
uniform vec3 uPlain;
uniform float uCenter;
uniform float uRadius;
uniform float uFront;
uniform vec3 uOpening;
uniform float uTail;
uniform float uSlack;
uniform float uVanish;
uniform float uShade;
out float vEdge;
out float vHalf;
out vec3 vColor;
out float vAlpha;

float hash(float n) { return fract(sin(n * 127.1 + 11.7) * 43758.5453); }

float Perlin2D(vec2 P) {
  vec2 Pi = floor(P);
  vec4 Pf_Pfmin1 = P.xyxy - vec4(Pi, Pi + 1.0);
  vec4 Pt = vec4(Pi.xy, Pi.xy + 1.0);
  Pt = Pt - floor(Pt * (1.0 / 71.0)) * 71.0;
  Pt += vec2(26.0, 161.0).xyxy;
  Pt *= Pt;
  Pt = Pt.xzxz * Pt.yyww;
  vec4 hash_x = fract(Pt * (1.0 / 951.135664));
  vec4 hash_y = fract(Pt * (1.0 / 642.949883));
  vec4 grad_x = hash_x - 0.49999;
  vec4 grad_y = hash_y - 0.49999;
  vec4 grad_results = inversesqrt(grad_x * grad_x + grad_y * grad_y) * (grad_x * Pf_Pfmin1.xzxz + grad_y * Pf_Pfmin1.yyww);
  grad_results *= 1.4142135623730950;
  vec2 blend = Pf_Pfmin1.xy * Pf_Pfmin1.xy * Pf_Pfmin1.xy * (Pf_Pfmin1.xy * (Pf_Pfmin1.xy * 6.0 - 15.0) + 10.0);
  vec4 blend2 = vec4(blend, vec2(1.0 - blend));
  return dot(grad_results, blend2.zxzx * blend2.wwyy);
}

// y in pixels, how free the strand is, how near the front it is, and how far it's gone.
vec4 place(float x, float id, float stem, float perStem, out float gone) {
  float lag = (hash(id) - 0.5) * 0.09;
  float soft = clamp(190.0 / uSize.x, 0.08, 0.3);
  float at = x + lag;
  float fromFront = 1.0 - smoothstep(uFront - soft, uFront + 0.02, at);
  fromFront *= step(0.0005, uFront);
  float fromOpening = uOpening.z * smoothstep(uOpening.x - 0.05, uOpening.x + 0.035, at)
    * (1.0 - smoothstep(uOpening.y - 0.035, uOpening.y + 0.05, at));
  float fromTail = uTail * smoothstep(0.60, 1.12, x + lag * 2.6);
  // Not max(), which would leave a corner where two of them meet.
  float free = 1.0 - (1.0 - fromFront) * (1.0 - fromOpening) * (1.0 - fromTail);

  float px = x * uSize.x;
  float turn = id / uCount * 6.2831853 * 5.0 + px * 0.021 - uTime * 0.35;
  float ring = mix(0.62, 1.0, sqrt(hash(id + 31.0)));
  float drift = Perlin2D(vec2(px * 0.006 + id * 0.37, uTime * 0.16 + id));
  float slack = uSlack * (0.6 + 0.8 * hash(id + 5.0));
  float cord = uCenter + sin(turn) * uRadius * ring * (1.0 + slack * 0.8) + drift * uRadius * (0.10 + slack * 1.8);

  float inStem = (floor(id / 6.0) + 0.5) / perStem - 0.5;
  float sway = Perlin2D(vec2(px * 0.0042 + stem * 7.3, uTime * 0.22 + inStem * 0.9));
  float open = uTargets[int(stem)] + inStem * 9.0 + sway * 11.0;
  float between = free * (1.0 - free) * 4.0;
  float loose = Perlin2D(vec2(px * 0.011 + id * 3.1, uTime * 0.3)) * between * uRadius * 1.1;
  gone = uVanish * max(fromFront * smoothstep(0.93, 1.0, fromFront), fromOpening * smoothstep(0.93, 1.0, fromOpening));
  return vec4(mix(cord, open, free) + loose, free, cos(turn), 0.0);
}

void main() {
  float id = float(gl_InstanceID);
  float stem = mod(id, 6.0);
  float perStem = ceil(uCount / 6.0);
  float x = aPoint.x * 1.02 - 0.01;
  float gone; float skip;
  vec4 here = place(x, id, stem, perStem, gone);
  float stride = 2.0 / uSize.x;
  float slope = (place(x + stride, id, stem, perStem, skip).x - here.x) / 2.0;
  vec2 normal = normalize(vec2(-slope, 1.0));

  float depth = here.z * 0.5 + 0.5;
  float free = here.y;
  float width = mix(1.5 + depth * 0.9, 1.35, free);
  float halfDrawn = width * 0.5 + 0.75;
  vec2 at = vec2(x * uSize.x, here.x) + normal * aPoint.y * halfDrawn;
  gl_Position = vec4(at.x / uSize.x * 2.0 - 1.0, 1.0 - at.y / uSize.y * 2.0, 0.0, 1.0);

  // Threads at the back of the cord are in shadow. They take on their colour as they part.
  vec3 dyed = uColors[int(stem)];
  float light = mix(uShade + (1.0 - uShade) * depth * depth, 0.95, free);
  vColor = mix(mix(uPlain, dyed, 0.42), dyed, smoothstep(0.02, 0.55, free)) * light;
  vAlpha = (1.0 - gone) * mix(1.0, 0.62 + 0.38 * hash(id + 9.0), free);
  vEdge = aPoint.y * halfDrawn;
  vHalf = width * 0.5;
}`;

const FRAGMENT = `#version 300 es
precision highp float;
in float vEdge;
in float vHalf;
in vec3 vColor;
in float vAlpha;
out vec4 outColor;
void main() {
  float coverage = (1.0 - smoothstep(vHalf - 0.35, vHalf + 0.75, abs(vEdge))) * vAlpha;
  outColor = vec4(vColor * coverage, coverage);
}`;

const NAMES = [
  'uTime', 'uSize', 'uCount', 'uTargets', 'uColors', 'uPlain', 'uCenter', 'uRadius',
  'uFront', 'uOpening', 'uTail', 'uSlack', 'uVanish', 'uShade'
];
const MAX_RENDER_DIM = 2560;
const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

const link = (gl: WebGL2RenderingContext) => {
  const program = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
    const shader = gl.createShader(type);
    if (!shader || !program) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      console.warn('the thread animation is off:', gl.getShaderInfoLog(shader));
      return null;
    }
    gl.attachShader(program, shader);
    gl.deleteShader(shader);
  }
  if (!program) return null;
  gl.linkProgram(program);
  return gl.getProgramParameter(program, gl.LINK_STATUS) ? program : null;
};

/** Eases `value` towards `target`, the same at any frame rate. */
const ease = (value: number, target: number, dt: number, rate: number) =>
  Math.abs(target - value) < 0.0004 ? target : value + (target - value) * (1 - Math.exp(-dt * rate));

const Unravel = (props: UnravelProps) => {
  const boxRef = useRef<HTMLDivElement>(null);
  const propsRef = useRef(props);
  propsRef.current = props;
  const wakeRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    const box = boxRef.current;
    if (!box) return undefined;
    // Made here, because a canvas whose context was given back can't get another.
    const canvas = document.createElement('canvas');
    canvas.className = 'absolute inset-0 block h-full w-full';
    canvas.setAttribute('aria-hidden', 'true');
    box.append(canvas);
    const gl = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false });
    const program = gl && link(gl);
    if (!gl || !program) {
      canvas.remove();
      return undefined;
    }
    const at = Object.fromEntries(NAMES.map(name => [name, gl.getUniformLocation(program, name)]));
    const vao = gl.createVertexArray();
    const buffer = gl.createBuffer();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    const point = gl.getAttribLocation(program, 'aPoint');
    gl.enableVertexAttribArray(point);
    gl.vertexAttribPointer(point, 2, gl.FLOAT, false, 0, 0);

    const probe = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    const toRgb = (color: string): number[] => {
      if (!probe) return [1, 1, 1];
      const name = /^var\((.+)\)$/.exec(color)?.[1];
      probe.fillStyle = name ? getComputedStyle(box).getPropertyValue(name).trim() : color;
      probe.fillRect(0, 0, 1, 1);
      return [...probe.getImageData(0, 0, 1, 1).data.slice(0, 3)].map(v => v / 255);
    };

    const first = propsRef.current;
    const now = {
      time: 20,
      front: first.front ?? 0,
      opening: [...(first.opening ?? [0, 0, 0])],
      tail: first.tail ?? 0,
      slack: first.slack ?? 0,
      center: first.center,
      targets: [...first.targets],
      colors: [] as number[],
      colorKey: '',
      plain: [1, 1, 1],
      shade: 0.1,
      segments: 0
    };
    let size = [1, 1];
    let raf = 0;
    let last = 0;
    let visible = true;

    const draw = () => {
      const p = propsRef.current;
      const key = [...p.colors, p.plain, p.theme].join();
      if (key !== now.colorKey) {
        now.colorKey = key;
        now.colors = p.colors.flatMap(toRgb);
        now.plain = toRgb(p.plain);
        now.shade = Number(getComputedStyle(box).getPropertyValue('--shade')) || 0.1;
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.enable(gl.BLEND);
      gl.blendEquation(gl.MAX);
      gl.blendFunc(gl.ONE, gl.ONE);
      gl.useProgram(program);
      gl.bindVertexArray(vao);
      const strands = p.strands ?? 84;
      gl.uniform1f(at.uTime ?? null, now.time);
      gl.uniform2f(at.uSize ?? null, size[0] ?? 1, size[1] ?? 1);
      gl.uniform1f(at.uCount ?? null, strands);
      gl.uniform1fv(at.uTargets ?? null, now.targets);
      gl.uniform3fv(at.uColors ?? null, now.colors);
      gl.uniform3fv(at.uPlain ?? null, now.plain);
      gl.uniform1f(at.uCenter ?? null, now.center);
      gl.uniform1f(at.uRadius ?? null, p.radius ?? 26);
      gl.uniform1f(at.uFront ?? null, now.front);
      gl.uniform3fv(at.uOpening ?? null, now.opening);
      gl.uniform1f(at.uTail ?? null, now.tail);
      gl.uniform1f(at.uSlack ?? null, now.slack);
      gl.uniform1f(at.uVanish ?? null, p.vanish ? 1 : 0);
      gl.uniform1f(at.uShade ?? null, now.shade);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, (now.segments + 1) * 2, strands);
    };

    const step = (dt: number) => {
      const p = propsRef.current;
      now.time += dt;
      // Progress comes in jumps, a chunk at a time. The front takes about a second to follow.
      now.front = ease(now.front, p.front ?? 0, dt, 2.6);
      const opening = p.opening ?? [now.opening[0] ?? 0, now.opening[1] ?? 0, 0];
      // An opening that was shut can begin anywhere. One that's open slides there.
      const shut = (now.opening[2] ?? 0) < 0.02;
      now.opening = opening.map((v, i) => (shut && i < 2 ? v : ease(now.opening[i] ?? 0, v, dt, 4.5)));
      now.tail = ease(now.tail, p.tail ?? 0, dt, 2.5);
      now.slack = ease(now.slack, p.slack ?? 0, dt, 4);
      now.center = ease(now.center, p.center, dt, 8);
      now.targets = p.targets.map((v, i) => ease(now.targets[i] ?? v, v, dt, 8));
      p.onFrame?.(now.front, now.opening);
    };

    const frame = (time: number) => {
      raf = 0;
      if (!visible || document.hidden) return;
      const dt = last ? Math.min(0.05, (time - last) / 1000) : 1 / 60;
      last = time;
      step(dt);
      draw();
      raf = requestAnimationFrame(frame);
    };
    const wake = () => {
      if (propsRef.current.still) {
        step(60); // Everything arrives at once.
        now.time = 20;
        draw();
      } else if (!raf && visible && !document.hidden) {
        last = 0;
        raf = requestAnimationFrame(frame);
      }
    };

    const resize = () => {
      const [width, height] = [Math.max(1, box.clientWidth), Math.max(1, box.clientHeight)];
      const wanted = Math.min(window.devicePixelRatio || 1, 2);
      const dpr = Math.min(wanted, MAX_RENDER_DIM / Math.max(width, height));
      size = [width, height];
      canvas.width = Math.round(width * dpr);
      canvas.height = Math.round(height * dpr);
      const segments = clamp(Math.round(width / 4), 96, 640);
      if (segments !== now.segments) {
        now.segments = segments;
        const points = new Float32Array((segments + 1) * 4);
        for (let i = 0; i <= segments; i++) points.set([i / segments, -1, i / segments, 1], i * 4);
        gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
        gl.bufferData(gl.ARRAY_BUFFER, points, gl.STATIC_DRAW);
      }
      draw();
    };

    const resizeObserver = new ResizeObserver(resize);
    resizeObserver.observe(box);
    const intersection = new IntersectionObserver(entries => {
      visible = entries.some(entry => entry.isIntersecting);
      wake();
    });
    intersection.observe(box);
    document.addEventListener('visibilitychange', wake);
    resize();
    wakeRef.current = wake;
    wake();

    return () => {
      cancelAnimationFrame(raf);
      wakeRef.current = null;
      resizeObserver.disconnect();
      intersection.disconnect();
      document.removeEventListener('visibilitychange', wake);
      gl.deleteBuffer(buffer);
      gl.deleteVertexArray(vao);
      gl.deleteProgram(program);
      gl.getExtension('WEBGL_lose_context')?.loseContext();
      canvas.remove();
    };
  }, []);

  useEffect(() => {
    if (props.still) wakeRef.current?.();
  });

  return <div ref={boxRef} className={`pointer-events-none ${props.className ?? ''}`} />;
};

export default Unravel;
