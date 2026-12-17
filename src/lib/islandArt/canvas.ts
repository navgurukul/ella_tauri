/**
 * A canvas for the island art that records what Ella Mobile's painters draw
 * (Flutter's `Canvas`: save, restore, translate, scale, rotate, clip, draw)
 * as marks an SVG can show, so each Dart painter ports line for line.
 */

import { ArtPath, IDENTITY, multiply, rect, type Matrix, type Point, type Rect } from "./path";

/** A colour as Flutter writes it: 0xAARRGGBB. */
export type Color = number;

export function channels(color: Color): [number, number, number, number] {
  return [(color >>> 16) & 0xff, (color >>> 8) & 0xff, color & 0xff, (color >>> 24) & 0xff];
}

export function fromChannels(r: number, g: number, b: number, a: number): Color {
  const c = (v: number) => Math.min(255, Math.max(0, Math.round(v)));
  return ((c(a) << 24) | (c(r) << 16) | (c(g) << 8) | c(b)) >>> 0;
}

/** Flutter's `Color.lerp`. */
export function lerpColor(a: Color, b: Color, t: number): Color {
  const [ar, ag, ab, aa] = channels(a);
  const [br, bg, bb, ba] = channels(b);
  return fromChannels(ar + (br - ar) * t, ag + (bg - ag) * t, ab + (bb - ab) * t, aa + (ba - aa) * t);
}

/** Flutter's `withValues(alpha: …)` / `withOpacity`. */
export function withAlpha(color: Color, alpha: number): Color {
  const [r, g, b] = channels(color);
  return fromChannels(r, g, b, alpha * 255);
}

/** A colour from CSS hex, `#RRGGBB` or `#AARRGGBB`. */
export function hex(css: string): Color {
  const digits = css.replace("#", "");
  return Number.parseInt(digits.length === 6 ? `FF${digits}` : digits, 16) >>> 0;
}

export function cssColor(color: Color): string {
  const [r, g, b, a] = channels(color);
  if (a === 255) return `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
  return `rgba(${r},${g},${b},${Math.round((a / 255) * 1000) / 1000})`;
}

export interface LinearShader {
  kind: "linear";
  from: Point;
  to: Point;
  colors: Color[];
  stops?: number[];
}

export interface RadialShader {
  kind: "radial";
  center: Point;
  radius: number;
  colors: Color[];
  stops?: number[];
}

export type Shader = LinearShader | RadialShader;

export const gradient = {
  linear: (from: Point, to: Point, colors: Color[], stops?: number[]): LinearShader => ({
    kind: "linear",
    from,
    to,
    colors,
    stops,
  }),
  radial: (center: Point, radius: number, colors: Color[], stops?: number[]): RadialShader => ({
    kind: "radial",
    center,
    radius,
    colors,
    stops,
  }),
};

/** Flutter's `Paint`, as much of it as the island painters set. */
export interface Paint {
  color?: Color;
  style?: "fill" | "stroke";
  strokeWidth?: number;
  strokeCap?: "butt" | "round" | "square";
  strokeJoin?: "miter" | "round" | "bevel";
  shader?: Shader;
}

export function fill(color: Color): Paint {
  return { color };
}

export function stroke(color: Color, width: number, cap: Paint["strokeCap"] = "butt", join?: Paint["strokeJoin"]): Paint {
  return { color, style: "stroke", strokeWidth: width, strokeCap: cap, strokeJoin: join };
}

/** A clip in force, in the art's own coordinates. */
export interface Clip {
  d: string;
  transform: Matrix;
  evenOdd: boolean;
}

/** One thing drawn: a path, where it sits, and how it is painted. */
export interface Mark {
  d: string;
  transform: Matrix;
  evenOdd: boolean;
  paint: Paint;
  clips: Clip[];
  /** Drawn at this opacity, as inside Flutter's `saveLayer` with an
   * alpha paint. */
  opacity?: number;
}

export class ArtCanvas {
  readonly marks: Mark[] = [];
  private matrix: Matrix = IDENTITY;
  private clips: Clip[] = [];
  private opacity = 1;
  private readonly stack: Array<{ matrix: Matrix; clips: Clip[]; opacity: number }> = [];

  save(): void {
    this.stack.push({ matrix: this.matrix, clips: this.clips, opacity: this.opacity });
  }

  /** Flutter's `saveLayer` with a paint whose alpha fades the layer. Each
   * mark in it fades on its own, which is close where they do not overlap. */
  saveLayer(alpha = 1): void {
    this.save();
    this.opacity *= alpha;
  }

  restore(): void {
    const state = this.stack.pop();
    if (!state) return;
    this.matrix = state.matrix;
    this.clips = state.clips;
    this.opacity = state.opacity;
  }

  translate(dx: number, dy: number): void {
    this.matrix = multiply(this.matrix, [1, 0, 0, 1, dx, dy]);
  }

  scale(sx: number, sy = sx): void {
    this.matrix = multiply(this.matrix, [sx, 0, 0, sy, 0, 0]);
  }

  /** Turns by `radians`, clockwise on the screen. */
  rotate(radians: number): void {
    const c = Math.cos(radians);
    const s = Math.sin(radians);
    this.matrix = multiply(this.matrix, [c, s, -s, c, 0, 0]);
  }

  transform(m: Matrix): void {
    this.matrix = multiply(this.matrix, m);
  }

  get currentMatrix(): Matrix {
    return this.matrix;
  }

  clipPath(path: ArtPath): void {
    this.clips = [...this.clips, { d: path.toSvg(), transform: this.matrix, evenOdd: path.evenOdd }];
  }

  clipRect(r: Rect): void {
    this.clipPath(new ArtPath().addRect(r));
  }

  drawPath(path: ArtPath, paint: Paint): void {
    if (path.segments.length === 0) return;
    this.marks.push({
      d: path.toSvg(),
      transform: this.matrix,
      evenOdd: path.evenOdd,
      paint,
      clips: this.clips,
      opacity: this.opacity < 1 ? this.opacity : undefined,
    });
  }

  /** Mobile's `paintShape`: SVG path data filled in one colour. */
  drawShape(color: Color, d: string): void {
    this.drawPath(ArtPath.parse(d), fill(color));
  }

  drawCircle(center: Point, radius: number, paint: Paint): void {
    this.drawPath(new ArtPath().addOval(rect.circle(center, radius)), paint);
  }

  drawOval(r: Rect, paint: Paint): void {
    this.drawPath(new ArtPath().addOval(r), paint);
  }

  drawRect(r: Rect, paint: Paint): void {
    this.drawPath(new ArtPath().addRect(r), paint);
  }

  drawRRect(r: Rect, radii: [Point, Point, Point, Point] | number, paint: Paint): void {
    this.drawPath(new ArtPath().addRRect(r, radii), paint);
  }

  drawLine(from: Point, to: Point, paint: Paint): void {
    this.drawPath(new ArtPath().moveTo(from[0], from[1]).lineTo(to[0], to[1]), { ...paint, style: "stroke" });
  }

  drawArc(r: Rect, start: number, sweep: number, useCenter: boolean, paint: Paint): void {
    const path = new ArtPath();
    if (useCenter) {
      const [cx, cy] = rect.center(r);
      path.moveTo(cx, cy);
      path.arcTo(r, start, sweep, false);
      path.close();
    } else {
      path.arcTo(r, start, sweep, true);
    }
    this.drawPath(path, paint);
  }
}

/**
 * Dart's own `Random(seed)` on the Dart VM, so art Mobile scatters from a
 * seed (the grain on a trail stone) falls in the same places here: a
 * multiply-with-carry generator, its seed mixed by Thomas Wang's hash.
 */
export class DartRandom {
  private state: bigint;

  constructor(seed: number) {
    const u = (v: bigint) => BigInt.asUintN(64, v);
    let n = u(BigInt(seed));
    n = u(u(~n) + u(n << 21n));
    n = n ^ (n >> 24n);
    n = u(n * 265n);
    n = n ^ (n >> 14n);
    n = u(n * 21n);
    n = n ^ (n >> 28n);
    n = u(n + u(n << 31n));
    if (n === 0n) n = 0x5a17n;
    this.state = n;
    for (let i = 0; i < 4; i++) this.next();
  }

  private next(): void {
    const lo = this.state & 0xffffffffn;
    const hi = this.state >> 32n;
    this.state = BigInt.asUintN(64, 0xffffda61n * lo + hi);
  }

  nextInt(max: number): number {
    if ((max & -max) === max) {
      this.next();
      return Number(this.state & 0xffffffffn & BigInt(max - 1));
    }
    let rnd32: number;
    let result: number;
    do {
      this.next();
      rnd32 = Number(this.state & 0xffffffffn);
      result = rnd32 % max;
    } while (rnd32 - result + max > 2 ** 32);
    return result;
  }

  nextDouble(): number {
    return (this.nextInt(1 << 26) * 2 ** 27 + this.nextInt(1 << 27)) / 2 ** 53;
  }

  nextBool(): boolean {
    return this.nextInt(2) === 0;
  }
}
