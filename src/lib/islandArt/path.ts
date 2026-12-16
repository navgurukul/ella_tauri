/**
 * Paths for the island art, as Flutter's `Path` holds them on Ella Mobile:
 * built from SVG path data (Mobile's `parseSvgPath`) or a step at a time,
 * moved and turned, measured, and asked whether a point is inside.
 *
 * A path keeps its own points absolute, in moves, lines, cubic and
 * quadratic curves only, so moving it is moving its points and SVG can draw
 * it as it is.
 */

export type Point = [number, number];

/** An affine transform, as SVG's `matrix(a b c d e f)`:
 * x' = a·x + c·y + e, y' = b·x + d·y + f. */
export type Matrix = [number, number, number, number, number, number];

export const IDENTITY: Matrix = [1, 0, 0, 1, 0, 0];

/** `m` then `n`: the transform that applies `n` first and `m` after, as a
 * canvas does when `n` is set on top of `m`. */
export function multiply(m: Matrix, n: Matrix): Matrix {
  return [
    m[0] * n[0] + m[2] * n[1],
    m[1] * n[0] + m[3] * n[1],
    m[0] * n[2] + m[2] * n[3],
    m[1] * n[2] + m[3] * n[3],
    m[0] * n[4] + m[2] * n[5] + m[4],
    m[1] * n[4] + m[3] * n[5] + m[5],
  ];
}

export function apply(m: Matrix, [x, y]: Point): Point {
  return [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
}

export type Segment =
  | { k: "M"; p: Point }
  | { k: "L"; p: Point }
  | { k: "Q"; c: Point; p: Point }
  | { k: "C"; c1: Point; c2: Point; p: Point }
  | { k: "Z" };

export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export const rect = {
  ltwh: (left: number, top: number, width: number, height: number): Rect => ({
    left,
    top,
    right: left + width,
    bottom: top + height,
  }),
  ltrb: (left: number, top: number, right: number, bottom: number): Rect => ({ left, top, right, bottom }),
  centre: ([x, y]: Point, width: number, height: number): Rect => ({
    left: x - width / 2,
    top: y - height / 2,
    right: x + width / 2,
    bottom: y + height / 2,
  }),
  circle: ([x, y]: Point, r: number): Rect => ({ left: x - r, top: y - r, right: x + r, bottom: y + r }),
  shift: (r: Rect, [dx, dy]: Point): Rect => ({
    left: r.left + dx,
    top: r.top + dy,
    right: r.right + dx,
    bottom: r.bottom + dy,
  }),
  width: (r: Rect) => r.right - r.left,
  height: (r: Rect) => r.bottom - r.top,
  center: (r: Rect): Point => [(r.left + r.right) / 2, (r.top + r.bottom) / 2],
};

/** A cubic's control-point distance for a quarter circle. */
const KAPPA = 0.5522847498307936;

export class ArtPath {
  segments: Segment[] = [];
  /** Flutter's `PathFillType.evenOdd`. */
  evenOdd = false;
  private start: Point = [0, 0];
  private at: Point = [0, 0];
  private rings?: Array<{ points: Point[]; closed: boolean }>;
  private ringsFor = -1;

  static parse(d: string): ArtPath {
    return parseSvgPath(d);
  }

  copy(): ArtPath {
    const path = new ArtPath();
    path.segments = this.segments.map((s) => ({ ...s }) as Segment);
    path.evenOdd = this.evenOdd;
    path.start = this.start;
    path.at = this.at;
    return path;
  }

  get current(): Point {
    return this.at;
  }

  /** Flutter starts a path drawn into without a move at its origin, and a
   * new subpath after a close where the last one began. */
  private ensureStarted() {
    const last = this.segments[this.segments.length - 1];
    if (!last) this.moveTo(0, 0);
    else if (last.k === "Z") this.moveTo(this.start[0], this.start[1]);
  }

  moveTo(x: number, y: number): this {
    this.segments.push({ k: "M", p: [x, y] });
    this.start = this.at = [x, y];
    return this;
  }

  relativeMoveTo(dx: number, dy: number): this {
    return this.moveTo(this.at[0] + dx, this.at[1] + dy);
  }

  lineTo(x: number, y: number): this {
    this.ensureStarted();
    this.segments.push({ k: "L", p: [x, y] });
    this.at = [x, y];
    return this;
  }

  relativeLineTo(dx: number, dy: number): this {
    return this.lineTo(this.at[0] + dx, this.at[1] + dy);
  }

  quadraticBezierTo(cx: number, cy: number, x: number, y: number): this {
    this.ensureStarted();
    this.segments.push({ k: "Q", c: [cx, cy], p: [x, y] });
    this.at = [x, y];
    return this;
  }

  relativeQuadraticBezierTo(cx: number, cy: number, x: number, y: number): this {
    const [ax, ay] = this.at;
    return this.quadraticBezierTo(ax + cx, ay + cy, ax + x, ay + y);
  }

  cubicTo(x1: number, y1: number, x2: number, y2: number, x: number, y: number): this {
    this.ensureStarted();
    this.segments.push({ k: "C", c1: [x1, y1], c2: [x2, y2], p: [x, y] });
    this.at = [x, y];
    return this;
  }

  relativeCubicTo(x1: number, y1: number, x2: number, y2: number, x: number, y: number): this {
    const [ax, ay] = this.at;
    return this.cubicTo(ax + x1, ay + y1, ax + x2, ay + y2, ax + x, ay + y);
  }

  /** Flutter's `conicTo` with a weight, as a quadratic when it is 1 and
   * otherwise as the cubic that best matches the conic. */
  conicTo(x1: number, y1: number, x2: number, y2: number, w: number): this {
    if (Math.abs(w - 1) < 1e-9) return this.quadraticBezierTo(x1, y1, x2, y2);
    const [x0, y0] = this.at;
    const k = (4 * w) / (3 * (1 + w));
    return this.cubicTo(x0 + k * (x1 - x0), y0 + k * (y1 - y0), x2 + k * (x1 - x2), y2 + k * (y1 - y2), x2, y2);
  }

  close(): this {
    this.segments.push({ k: "Z" });
    this.at = this.start;
    return this;
  }

  /** An SVG elliptical arc from the current point, as cubics. */
  arcToPoint(
    x: number,
    y: number,
    radius: Point,
    rotation = 0,
    largeArc = false,
    clockwise = true,
  ): this {
    for (const [c1, c2, p] of arcCubics(this.at, radius[0], radius[1], rotation, largeArc, clockwise, [x, y])) {
      this.cubicTo(c1[0], c1[1], c2[0], c2[1], p[0], p[1]);
    }
    this.at = [x, y];
    return this;
  }

  /** Flutter's `arcTo`: an arc of the oval in `r`, from `start` round by
   * `sweep` radians, joined to the current point unless `moveTo`. */
  arcTo(r: Rect, start: number, sweep: number, forceMoveTo: boolean): this {
    const [cx, cy] = rect.center(r);
    const rx = rect.width(r) / 2;
    const ry = rect.height(r) / 2;
    const first: Point = [cx + rx * Math.cos(start), cy + ry * Math.sin(start)];
    if (forceMoveTo || this.segments.length === 0) this.moveTo(first[0], first[1]);
    else this.lineTo(first[0], first[1]);
    const pieces = Math.max(1, Math.ceil(Math.abs(sweep) / (Math.PI / 2) - 1e-9));
    const step = sweep / pieces;
    const t = (4 / 3) * Math.tan(step / 4);
    let a = start;
    for (let i = 0; i < pieces; i++) {
      const b = a + step;
      const p0: Point = [Math.cos(a), Math.sin(a)];
      const p1: Point = [Math.cos(b), Math.sin(b)];
      this.cubicTo(
        cx + rx * (p0[0] - t * p0[1]),
        cy + ry * (p0[1] + t * p0[0]),
        cx + rx * (p1[0] + t * p1[1]),
        cy + ry * (p1[1] - t * p1[0]),
        cx + rx * p1[0],
        cy + ry * p1[1],
      );
      a = b;
    }
    return this;
  }

  addArc(r: Rect, start: number, sweep: number): this {
    return this.arcTo(r, start, sweep, true);
  }

  addOval(r: Rect): this {
    const [cx, cy] = rect.center(r);
    const rx = rect.width(r) / 2;
    const ry = rect.height(r) / 2;
    const kx = rx * KAPPA;
    const ky = ry * KAPPA;
    // Flutter starts an oval at its right and runs clockwise.
    this.moveTo(cx + rx, cy);
    this.cubicTo(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
    this.cubicTo(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
    this.cubicTo(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
    this.cubicTo(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
    return this.close();
  }

  addRect(r: Rect): this {
    return this.moveTo(r.left, r.top).lineTo(r.right, r.top).lineTo(r.right, r.bottom).lineTo(r.left, r.bottom).close();
  }

  /** A rounded rectangle, each corner its own elliptical radius:
   * top left, top right, bottom right, bottom left. */
  addRRect(r: Rect, radii: [Point, Point, Point, Point] | number): this {
    const corners: [Point, Point, Point, Point] =
      typeof radii === "number"
        ? [
            [radii, radii],
            [radii, radii],
            [radii, radii],
            [radii, radii],
          ]
        : radii;
    const [tl, tr, br, bl] = corners.map(([x, y]) => [
      Math.min(Math.max(x, 0), rect.width(r) / 2),
      Math.min(Math.max(y, 0), rect.height(r) / 2),
    ]) as [Point, Point, Point, Point];
    const { left, top, right, bottom } = r;
    this.moveTo(left + tl[0], top);
    this.lineTo(right - tr[0], top);
    this.cubicTo(right - tr[0] * (1 - KAPPA), top, right, top + tr[1] * (1 - KAPPA), right, top + tr[1]);
    this.lineTo(right, bottom - br[1]);
    this.cubicTo(right, bottom - br[1] * (1 - KAPPA), right - br[0] * (1 - KAPPA), bottom, right - br[0], bottom);
    this.lineTo(left + bl[0], bottom);
    this.cubicTo(left + bl[0] * (1 - KAPPA), bottom, left, bottom - bl[1] * (1 - KAPPA), left, bottom - bl[1]);
    this.lineTo(left, top + tl[1]);
    this.cubicTo(left, top + tl[1] * (1 - KAPPA), left + tl[0] * (1 - KAPPA), top, left + tl[0], top);
    return this.close();
  }

  addPolygon(points: Point[], close: boolean): this {
    points.forEach(([x, y], i) => (i === 0 ? this.moveTo(x, y) : this.lineTo(x, y)));
    return close ? this.close() : this;
  }

  /** Another path's segments, moved by `offset`. */
  addPath(other: ArtPath, offset: Point = [0, 0]): this {
    const moved = other.shift(offset);
    this.segments.push(...moved.segments);
    this.at = moved.at;
    this.start = moved.start;
    return this;
  }

  shift([dx, dy]: Point): ArtPath {
    return this.transform([1, 0, 0, 1, dx, dy]);
  }

  /** A copy with every point moved by `m`. */
  transform(m: Matrix): ArtPath {
    const t = (p: Point) => apply(m, p);
    const path = new ArtPath();
    path.evenOdd = this.evenOdd;
    path.segments = this.segments.map((s) => {
      switch (s.k) {
        case "M":
        case "L":
          return { k: s.k, p: t(s.p) };
        case "Q":
          return { k: "Q", c: t(s.c), p: t(s.p) };
        case "C":
          return { k: "C", c1: t(s.c1), c2: t(s.c2), p: t(s.p) };
        default:
          return s;
      }
    });
    path.start = t(this.start);
    path.at = t(this.at);
    return path;
  }

  /** The path as SVG path data, rounded to a hundredth of a point. */
  toSvg(): string {
    const n = (v: number) => {
      const r = Math.round(v * 100) / 100;
      return Object.is(r, -0) ? "0" : String(r);
    };
    const p = ([x, y]: Point) => `${n(x)} ${n(y)}`;
    return this.segments
      .map((s) => {
        switch (s.k) {
          case "M":
          case "L":
            return `${s.k}${p(s.p)}`;
          case "Q":
            return `Q${p(s.c)} ${p(s.p)}`;
          case "C":
            return `C${p(s.c1)} ${p(s.c2)} ${p(s.p)}`;
          default:
            return "Z";
        }
      })
      .join("");
  }

  /** The box round its points and control points, as Flutter's
   * `getBounds` gives it. */
  getBounds(): Rect {
    let left = Infinity;
    let top = Infinity;
    let right = -Infinity;
    let bottom = -Infinity;
    const take = ([x, y]: Point) => {
      left = Math.min(left, x);
      top = Math.min(top, y);
      right = Math.max(right, x);
      bottom = Math.max(bottom, y);
    };
    for (const s of this.segments) {
      if (s.k === "Z") continue;
      if (s.k === "Q") take(s.c);
      if (s.k === "C") {
        take(s.c1);
        take(s.c2);
      }
      take(s.p);
    }
    return left === Infinity ? { left: 0, top: 0, right: 0, bottom: 0 } : { left, top, right, bottom };
  }

  /** Its outline as polylines, a closed one per closed subpath. */
  flatten(tolerance = 0.25): Array<{ points: Point[]; closed: boolean }> {
    const result: Array<{ points: Point[]; closed: boolean }> = [];
    let points: Point[] = [];
    let at: Point = [0, 0];
    let start: Point = [0, 0];
    const finish = (closed: boolean) => {
      if (points.length > 1) result.push({ points, closed });
      points = [];
    };
    for (const s of this.segments) {
      switch (s.k) {
        case "M":
          finish(false);
          at = start = s.p;
          points = [s.p];
          break;
        case "L":
          if (points.length === 0) points = [at];
          points.push(s.p);
          at = s.p;
          break;
        case "Q": {
          if (points.length === 0) points = [at];
          const steps = curveSteps([at, s.c, s.p], tolerance);
          for (let i = 1; i <= steps; i++) {
            const t = i / steps;
            const u = 1 - t;
            points.push([
              u * u * at[0] + 2 * u * t * s.c[0] + t * t * s.p[0],
              u * u * at[1] + 2 * u * t * s.c[1] + t * t * s.p[1],
            ]);
          }
          at = s.p;
          break;
        }
        case "C": {
          if (points.length === 0) points = [at];
          const steps = curveSteps([at, s.c1, s.c2, s.p], tolerance);
          for (let i = 1; i <= steps; i++) {
            const t = i / steps;
            const u = 1 - t;
            points.push([
              u * u * u * at[0] + 3 * u * u * t * s.c1[0] + 3 * u * t * t * s.c2[0] + t * t * t * s.p[0],
              u * u * u * at[1] + 3 * u * u * t * s.c1[1] + 3 * u * t * t * s.c2[1] + t * t * t * s.p[1],
            ]);
          }
          at = s.p;
          break;
        }
        case "Z":
          if (points.length === 0) points = [at];
          points.push(start);
          finish(true);
          at = start;
          break;
      }
    }
    finish(false);
    return result;
  }

  /** Whether `point` is inside, by the path's fill rule. Every subpath
   * counts as closed, as when it is filled. */
  contains([x, y]: Point): boolean {
    let winding = 0;
    let crossings = 0;
    // Asked again and again of one coast as the trail's stones are laid.
    if (!this.rings || this.ringsFor !== this.segments.length) {
      this.rings = this.flatten();
      this.ringsFor = this.segments.length;
    }
    for (const { points } of this.rings) {
      const ring = [...points, points[0]];
      for (let i = 0; i + 1 < ring.length; i++) {
        const [x0, y0] = ring[i];
        const [x1, y1] = ring[i + 1];
        if (y0 <= y ? y1 > y : y1 <= y) {
          const cross = x0 + ((y - y0) / (y1 - y0)) * (x1 - x0);
          if (cross > x) {
            crossings++;
            winding += y1 > y0 ? 1 : -1;
          }
        }
      }
    }
    return this.evenOdd ? crossings % 2 === 1 : winding !== 0;
  }

  /** How long each subpath's outline is, and the point at any length on
   * it, as Flutter's `computeMetrics`. */
  metrics(): PathMetric[] {
    return this.flatten(0.05).map(({ points, closed }) => new PathMetric(points, closed));
  }
}

export class PathMetric {
  readonly length: number;
  private readonly lengths: number[];

  constructor(
    readonly points: Point[],
    readonly isClosed: boolean,
  ) {
    this.lengths = [0];
    for (let i = 1; i < points.length; i++) {
      const [x0, y0] = points[i - 1];
      const [x1, y1] = points[i];
      this.lengths.push(this.lengths[i - 1] + Math.hypot(x1 - x0, y1 - y0));
    }
    this.length = this.lengths[this.lengths.length - 1];
  }

  /** The point at `distance` along, and the way the outline runs there. */
  tangentAt(distance: number): { position: Point; angle: number } {
    const d = Math.min(Math.max(distance, 0), this.length);
    let i = 1;
    while (i < this.lengths.length - 1 && this.lengths[i] < d) i++;
    const [x0, y0] = this.points[i - 1];
    const [x1, y1] = this.points[i];
    const span = this.lengths[i] - this.lengths[i - 1];
    const t = span > 0 ? (d - this.lengths[i - 1]) / span : 0;
    return { position: [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t], angle: Math.atan2(y1 - y0, x1 - x0) };
  }

  /** The part of the outline from `start` to `end`, as a path. */
  extractPath(start: number, end: number): ArtPath {
    const path = new ArtPath();
    const a = Math.max(0, start);
    const b = Math.min(this.length, end);
    if (b <= a) return path;
    const first = this.tangentAt(a).position;
    path.moveTo(first[0], first[1]);
    for (let i = 1; i < this.points.length - 1; i++) {
      if (this.lengths[i] > a && this.lengths[i] < b) path.lineTo(this.points[i][0], this.points[i][1]);
    }
    const last = this.tangentAt(b).position;
    path.lineTo(last[0], last[1]);
    return path;
  }
}

function curveSteps(points: Point[], tolerance: number): number {
  let length = 0;
  for (let i = 1; i < points.length; i++) {
    length += Math.hypot(points[i][0] - points[i - 1][0], points[i][1] - points[i - 1][1]);
  }
  return Math.min(200, Math.max(2, Math.ceil(Math.sqrt(length / tolerance))));
}

/** An SVG arc's cubics (the SVG spec's endpoint-to-centre conversion). */
function arcCubics(
  from: Point,
  rxIn: number,
  ryIn: number,
  degrees: number,
  largeArc: boolean,
  sweep: boolean,
  to: Point,
): Array<[Point, Point, Point]> {
  const [x1, y1] = from;
  const [x2, y2] = to;
  if (x1 === x2 && y1 === y2) return [];
  let rx = Math.abs(rxIn);
  let ry = Math.abs(ryIn);
  if (rx === 0 || ry === 0) return [[from, to, to]];
  const phi = (degrees * Math.PI) / 180;
  const cos = Math.cos(phi);
  const sin = Math.sin(phi);
  const dx = (x1 - x2) / 2;
  const dy = (y1 - y2) / 2;
  const xp = cos * dx + sin * dy;
  const yp = -sin * dx + cos * dy;
  const lambda = (xp * xp) / (rx * rx) + (yp * yp) / (ry * ry);
  if (lambda > 1) {
    rx *= Math.sqrt(lambda);
    ry *= Math.sqrt(lambda);
  }
  const num = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp;
  const den = rx * rx * yp * yp + ry * ry * xp * xp;
  let factor = Math.sqrt(Math.max(0, num / den));
  if (largeArc === sweep) factor = -factor;
  const cxp = (factor * rx * yp) / ry;
  const cyp = (-factor * ry * xp) / rx;
  const cx = cos * cxp - sin * cyp + (x1 + x2) / 2;
  const cy = sin * cxp + cos * cyp + (y1 + y2) / 2;
  const angle = (ux: number, uy: number, vx: number, vy: number) => {
    const a = Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
    return a;
  };
  const theta = angle(1, 0, (xp - cxp) / rx, (yp - cyp) / ry);
  let delta = angle((xp - cxp) / rx, (yp - cyp) / ry, (-xp - cxp) / rx, (-yp - cyp) / ry);
  if (!sweep && delta > 0) delta -= 2 * Math.PI;
  if (sweep && delta < 0) delta += 2 * Math.PI;
  const pieces = Math.max(1, Math.ceil(Math.abs(delta) / (Math.PI / 2) - 1e-9));
  const step = delta / pieces;
  const t = (4 / 3) * Math.tan(step / 4);
  const point = (a: number, ox = 0, oy = 0): Point => {
    const ex = rx * (Math.cos(a) + ox);
    const ey = ry * (Math.sin(a) + oy);
    return [cx + cos * ex - sin * ey, cy + sin * ex + cos * ey];
  };
  const result: Array<[Point, Point, Point]> = [];
  let a = theta;
  for (let i = 0; i < pieces; i++) {
    const b = a + step;
    result.push([
      point(a, -t * Math.sin(a), t * Math.cos(a)),
      point(b, t * Math.sin(b), -t * Math.cos(b)),
      i === pieces - 1 ? to : point(b),
    ]);
    a = b;
  }
  return result;
}

/** SVG path data as a path, every command Mobile's `parseSvgPath` takes:
 * M L H V C S Q T A Z, absolute and relative. */
export function parseSvgPath(d: string): ArtPath {
  const path = new ArtPath();
  const tokens = d.match(/[MmLlHhVvCcSsQqTtAaZz]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [];
  let i = 0;
  let command = "";
  let current: Point = [0, 0];
  let subpathStart: Point = [0, 0];
  let lastCubic: Point | null = null;
  let lastQuad: Point | null = null;
  const isCommand = (token: string | undefined) => token !== undefined && /^[A-Za-z]$/.test(token);
  const number = () => Number(tokens[i++]);
  const flag = () => {
    // Arc flags may run together with what follows ("a1 1 0 01 5 5").
    const token = tokens[i];
    if (token.length > 1 && (token[0] === "0" || token[0] === "1") && !token.includes(".")) {
      tokens[i] = token.slice(1);
      return token[0] === "1";
    }
    i++;
    return token === "1";
  };
  while (i < tokens.length) {
    if (isCommand(tokens[i])) {
      command = tokens[i++];
    } else if (command === "") {
      break;
    } else if (command === "M") {
      command = "L";
    } else if (command === "m") {
      command = "l";
    }
    const relative = command === command.toLowerCase();
    const resolve = (x: number, y: number): Point => (relative ? [current[0] + x, current[1] + y] : [x, y]);
    switch (command.toUpperCase()) {
      case "M":
        current = resolve(number(), number());
        subpathStart = current;
        path.moveTo(current[0], current[1]);
        lastCubic = lastQuad = null;
        break;
      case "L":
        current = resolve(number(), number());
        path.lineTo(current[0], current[1]);
        lastCubic = lastQuad = null;
        break;
      case "H": {
        const x = number();
        current = [relative ? current[0] + x : x, current[1]];
        path.lineTo(current[0], current[1]);
        lastCubic = lastQuad = null;
        break;
      }
      case "V": {
        const y = number();
        current = [current[0], relative ? current[1] + y : y];
        path.lineTo(current[0], current[1]);
        lastCubic = lastQuad = null;
        break;
      }
      case "C": {
        const c1 = resolve(number(), number());
        const c2 = resolve(number(), number());
        current = resolve(number(), number());
        path.cubicTo(c1[0], c1[1], c2[0], c2[1], current[0], current[1]);
        lastCubic = c2;
        lastQuad = null;
        break;
      }
      case "S": {
        const c1: Point = lastCubic ? [2 * current[0] - lastCubic[0], 2 * current[1] - lastCubic[1]] : current;
        const c2 = resolve(number(), number());
        current = resolve(number(), number());
        path.cubicTo(c1[0], c1[1], c2[0], c2[1], current[0], current[1]);
        lastCubic = c2;
        lastQuad = null;
        break;
      }
      case "Q": {
        const c = resolve(number(), number());
        current = resolve(number(), number());
        path.quadraticBezierTo(c[0], c[1], current[0], current[1]);
        lastQuad = c;
        lastCubic = null;
        break;
      }
      case "T": {
        const c: Point = lastQuad ? [2 * current[0] - lastQuad[0], 2 * current[1] - lastQuad[1]] : current;
        current = resolve(number(), number());
        path.quadraticBezierTo(c[0], c[1], current[0], current[1]);
        lastQuad = c;
        lastCubic = null;
        break;
      }
      case "A": {
        const rx = number();
        const ry = number();
        const rotation = number();
        const large = flag();
        const sweep = flag();
        const end = resolve(number(), number());
        path.arcToPoint(end[0], end[1], [rx, ry], rotation, large, sweep);
        current = end;
        lastCubic = lastQuad = null;
        break;
      }
      case "Z":
        path.close();
        current = subpathStart;
        lastCubic = lastQuad = null;
        break;
      default:
        i++;
    }
  }
  return path;
}
