/**
 * The stones the island trail is laid with, and the checkpoint stones and
 * cleared discs of its stops, from Ella Mobile's `trail_stone.dart` and
 * `island_stop.dart` (`StopButton`): what each stop stands on, and how much
 * of the trail round it is left without stones.
 */

import { ArtPath, type Point } from "./path";
import { type ArtCanvas, type Color, type Paint, DartRandom, gradient, hex, lerpColor } from "./canvas";

/** Hand-painted layers in map points. The crown meets the rim on a worn
 * edge and pulls back from it where the rock has chipped. Each cut has its
 * own tapered mineral marks, wide enough to read on a phone. */
class StoneCut {
  readonly outline: ArtPath;
  readonly crown: ArtPath;
  readonly fissure: ArtPath;
  readonly flecks: ArtPath;
  /** Grain and mica, scattered over the crown and kept inside it. */
  readonly grain: ArtPath;
  readonly mica: ArtPath;
  readonly width: number;

  constructor(seed: number, outline: string, crown: string, fissure: string, flecks: string) {
    this.outline = ArtPath.parse(outline);
    this.crown = ArtPath.parse(crown);
    this.fissure = ArtPath.parse(fissure);
    this.flecks = ArtPath.parse(flecks);
    // Render grain once in the rock's own coordinates so it stays fixed
    // when the map opens, scrolls, or lights up a stretch of trail.
    const random = new DartRandom(seed);
    const bounds = this.crown.getBounds();
    const dark = new ArtPath();
    const light = new ArtPath();
    for (let i = 0; i < 52; i++) {
      const x = bounds.left + random.nextDouble() * (bounds.right - bounds.left);
      const y = bounds.top + random.nextDouble() * (bounds.bottom - bounds.top);
      const w = 0.3 + random.nextDouble() * 1.2;
      const h = 0.2 + random.nextDouble() * 0.65;
      (i % 2 === 0 ? dark : light)
        .moveTo(x, y)
        .relativeLineTo(w * 0.55, -h)
        .relativeLineTo(w * 0.45, h * 0.65)
        .relativeLineTo(-w * 0.7, h * 0.65)
        .close();
    }
    // Mobile intersects these with the crown; here the crown clips them.
    this.grain = dark;
    this.mica = light;
    // How wide the cut is, along its outline itself: a path's own bounds
    // take in its curves' control points, which lie outside it.
    let left = Infinity;
    let right = -Infinity;
    for (const metric of this.outline.metrics()) {
      for (let d = 0; d < metric.length; d += 0.25) {
        const [x] = metric.tangentAt(d).position;
        left = Math.min(left, x);
        right = Math.max(right, x);
      }
    }
    this.width = right - left;
  }
}

const CUTS = [
  // River pebble with an off-centre shoulder and a worn stretch along its foot.
  new StoneCut(
    41,
    "M-7.1 -0.1 C-7.1 -3.1 -4.5 -6.3 -1.7 -6.3 " +
      "C-0.3 -6.3 0.6 -5.8 2 -5.6 C5 -5.2 7.5 -3.7 7.5 -0.6 " +
      "C7.5 1.1 6.5 2 5.8 3.3 C4.8 5.3 3.4 5.9 1.4 6 " +
      "C-0.4 6.1 -2.3 6.1 -3.6 5.5 C-5.9 4.5 -7.1 2.3 -7.1 -0.1Z",
    "M-6.7 -0.4 C-6.7 -3.2 -4.3 -6 -1.7 -6 " +
      "C-0.4 -6 0.5 -5.5 1.8 -5.3 C4.5 -4.9 6.7 -3.6 6.7 -1.2 " +
      "C6.7 0.4 5.7 1.1 5 2.1 C4 3.6 2.7 4.2 0.8 4.3 " +
      "C-0.9 4.4 -2.5 4.4 -3.6 3.9 C-5.5 3.1 -6.7 1.6 -6.7 -0.4Z",
    "M3.6 -3.7 L2 -1.8 L0.5 -1.3 L-0.4 0.6 L-0.6 -1.7 L1.4 -2.4Z",
    "M-5.3 -3.4 L-2.1 -4.6 L-3.1 -3.4 L-5.2 -2.6Z " + "M1.1 -0.9 L3.7 -1.5 L2 0Z",
  ),
  // Small river stone, worn smooth apart from two shallow pits.
  new StoneCut(
    18,
    "M-7.4 -1 C-7.1 -3.6 -3.6 -5.6 0 -5.4 Q3.5 -5.6 5.5 -3 " +
      "Q8.4 0 6.4 2.5 Q4.4 5.6 0.5 5.4 Q-3.3 5.2 -6.2 2.8 Q-7.7 1.4 -7.4 -1Z",
    "M-7 -1.3 Q-6.5 -4.2 -1.8 -5 Q2 -5.9 4.2 -3.9 " + "Q7.3 -1.6 5 0.8 Q2.4 3.3 -1.4 3.4 Q-5.6 3.2 -6.8 1.3Z",
    "M1.3 -0.6 Q2.1 -1.8 3.2 -1.3 L3.5 -0.5 L2 0.2Z " + "M-2 1.2 L-1.3 0.3 L-0.1 0.8 L-0.9 1.6Z",
    "M-5.8 -1.5 Q-4.6 -3.8 -2.1 -3.6 L-3.6 -2.2Z",
  ),
  // Split wedge with a hairline fracture off one shoulder.
  new StoneCut(
    32,
    "M-8 1 Q-8 -0.5 -6 -2 L-1.5 -5.8 Q0 -7 2 -6 L7 -2.8 " + "Q9 -1.4 8.5 0.5 L7 3 Q6 4.6 2.5 5 L-4.6 5 Q-7.6 4.4 -8 1Z",
    "M-7.5 0.8 L-5.5 -2.1 L-1.4 -5.6 Q0 -6.6 1.6 -5.8 L6.9 -2.6 " + "L7.6 -1.1 L4.6 1.5 L0.8 1.8 L-2.3 3.7 L-5.8 3Z",
    "M-4.8 -2.3 L-2 -1.7 L-0.3 -2.4 L1.6 -0.8 L-0.5 -1.4 L-2.1 -0.6Z",
    "M-3.4 -3 L-0.8 -5.3 L0.9 -5.2 L-0.4 -3.9Z " + "M3.1 0.2 L5 -0.6 L4.1 0.8Z",
  ),
  // Squarer block with a broken corner and a short mineral band.
  new StoneCut(
    65,
    "M-7.5 -2 Q-7 -4.6 -4.3 -5 L2 -5.4 Q4.1 -5.6 5.6 -4 L7.6 -1.2 " +
      "Q8.4 0.2 7.4 2 L4.7 4.6 Q3.8 5.5 1.4 5.2 L-5.2 4.5 Q-7.4 4 -7.6 1.8Z",
    "M-7 -2.1 Q-6.4 -4.4 -4 -4.8 L2.2 -5.2 L4.7 -4.4 L6.5 -2.1 " + "L5.5 0.4 L2.5 2.6 L-3 2.7 L-6.7 1.6Z",
    "M-5.4 0.2 L-2.8 -1.4 L-0.8 -1.2 L1.2 -2.4 L-0.4 -0.3 L-2.4 -0.3Z",
    "M-5.9 -2.7 L-3.6 -4 L-1.7 -3.8 L-3.4 -2.8Z " + "M1.8 1 L3.7 -0.1 L3 1.3Z",
  ),
];

const SHADOW: Paint = { color: 0x232d2931 };
const FISSURE: Paint = { color: 0x664f403e };
const FLECKS: Paint = { color: 0x80fff7db };
const GRAIN: Paint = { color: 0x484d4845 };
const MICA: Paint = { color: 0x78fff7e8 };

/** Shading for the island trail. */
export class TrailStonePaint {
  private readonly crownPaint: Paint;
  private readonly bevel: Paint;
  private readonly side: Paint;

  constructor(light: Color, face: Color, bevel: Color, side: Color) {
    this.crownPaint = { shader: gradient.linear([-4, -5], [3, 4], [light, face]) };
    this.bevel = { color: bevel };
    this.side = { color: side };
  }

  /** Includes the largest rotated cut, its sideways jitter and cast
   * shadow. */
  static fitsOn(coast: ArtPath, [x, y]: Point): boolean {
    return (
      coast.contains([x - 11, y - 11]) &&
      coast.contains([x + 12, y - 11]) &&
      coast.contains([x - 11, y + 14]) &&
      coast.contains([x + 12, y + 14])
    );
  }

  static readonly ahead = new TrailStonePaint(0xfffff8e9, 0xffdcd9cd, 0xffbfb9a9, 0xff928b80);

  /** A stop ahead, a checkpoint on the path: a warm sandstone a step
   * darker than the stones ahead, so it reads as a place to reach. Not the
   * island's colour, which says a stretch is walked. */
  static readonly checkpoint = new TrailStonePaint(0xfffbebcf, 0xffd9bf95, 0xffbc9c72, 0xff8a6c51);

  private static readonly walkedByColour = new Map<string, TrailStonePaint>();

  /** The stones of a walked stretch, in the island's colours. */
  static walked(color: string, deep: string): TrailStonePaint {
    const key = `${color}${deep}`;
    let paint = TrailStonePaint.walkedByColour.get(key);
    if (!paint) {
      const c = hex(color);
      const d = hex(deep);
      paint = new TrailStonePaint(
        lerpColor(c, 0xfff6e8c9, 0.56),
        lerpColor(c, 0xffc7bda8, 0.34),
        lerpColor(d, 0xffc4a387, 0.38),
        lerpColor(d, 0xff554640, 0.47),
      );
      TrailStonePaint.walkedByColour.set(key, paint);
    }
    return paint;
  }

  draw(canvas: ArtCanvas, at: Point, turn: number, index: number): void {
    this.paintCut(canvas, at, turn, CUTS[index % CUTS.length], 1, 2, [0.8, 3.2]);
  }

  /** How deep a checkpoint stone's side shows under its face. */
  static readonly checkpointSide = 3.6;

  /** The rounder cuts, which make the best checkpoints: the pebble, the
   * river stone and the block. */
  private static readonly checkpointCuts = [0, 1, 3];

  /** A checkpoint stone at `at`, `width` across: cut `index` of the
   * trail's set, lying nearly level, with a deeper side and shadow than a
   * trail stone's, as a big flat stone has. */
  drawCheckpoint(canvas: ArtCanvas, at: Point, index: number, width: number): void {
    const cut = CUTS[TrailStonePaint.checkpointCuts[index % TrailStonePaint.checkpointCuts.length]];
    this.paintCut(
      canvas,
      at,
      // A little off level, each its own way.
      index % 2 === 0 ? -0.05 : 0.06,
      cut,
      width / cut.width,
      TrailStonePaint.checkpointSide,
      [1.4, TrailStonePaint.checkpointSide + 2.2],
    );
  }

  private paintCut(
    canvas: ArtCanvas,
    at: Point,
    turn: number,
    cut: StoneCut,
    size: number,
    side: number,
    shadow: Point,
  ): void {
    canvas.save();
    canvas.translate(at[0], at[1]);

    // Shadow and side always fall down the screen, even around trail bends.
    canvas.save();
    canvas.translate(shadow[0], shadow[1]);
    canvas.rotate(turn);
    canvas.scale(size);
    canvas.drawPath(cut.outline, SHADOW);
    canvas.restore();
    canvas.save();
    canvas.translate(0, side);
    canvas.rotate(turn);
    canvas.scale(size);
    canvas.drawPath(cut.outline, this.side);
    canvas.restore();

    canvas.rotate(turn);
    canvas.scale(size);
    canvas.drawPath(cut.outline, this.bevel);
    canvas.drawPath(cut.crown, this.crownPaint);
    canvas.save();
    canvas.clipPath(cut.crown);
    canvas.drawPath(cut.grain, GRAIN);
    canvas.drawPath(cut.mica, MICA);
    canvas.restore();
    canvas.drawPath(cut.fissure, FISSURE);
    canvas.drawPath(cut.flecks, FLECKS);
    canvas.restore();
  }
}

/** What a stop shows (`StopState`). */
export type StopState = "ahead" | "current" | "ready" | "waiting" | "cleared";

/** The stops' buttons, and what each covers on the trail (`StopButton`). */
export const StopButton = {
  /** A stop ahead: its checkpoint stone, 44 across, about three trail
   * stones; and how far its side shows under it. */
  ahead: 22,
  aheadLip: TrailStonePaint.checkpointSide,
  /** A cleared stop, and its lip. */
  cleared: 27,
  clearedLip: 5,
  /** The learner's button on the map: 68 across, on a lip 6 deep. */
  button: 34,
  buttonLip: 6,
  /** Ella, once her lesson is ready: how wide she stands on her stop. */
  ella: 64,
  /** How far the trail's stones keep from a button. */
  trailMargin: 6,
  /** How much of the trail round a stop is left without stones. */
  stoneClear: 25,
  stoneClearLip: 5,

  /** What the button in `state` stands on, which the trail's stones keep
   * clear of: its face, swept down by its lip; or Ella's round body. */
  footprint(state: StopState): [number, number] {
    switch (state) {
      case "ahead":
        return [StopButton.ahead, StopButton.aheadLip];
      case "cleared":
        return [StopButton.cleared, StopButton.clearedLip];
      case "current":
      case "waiting":
        return [StopButton.button, StopButton.buttonLip];
      case "ready":
        return [StopButton.ella / 2, 0];
    }
  },

  /** Whether `point`, from a stop's middle, is where the button in `state`
   * stands, or within `margin` of it. */
  covers(state: StopState, [x, y]: Point, margin = 0): boolean {
    const [radius, lip] = StopButton.footprint(state);
    const down = Math.min(Math.max(y, 0), lip);
    return Math.hypot(x, y - down) < radius + margin;
  },

  /** Whether `point`, from a stop's middle, is too near the stop for one
   * of the trail's stones. */
  crowds([x, y]: Point, margin = 6): boolean {
    const down = Math.min(Math.max(y, 0), StopButton.stoneClearLip);
    return Math.hypot(x, y - down) < StopButton.stoneClear + margin;
  },

  /** How high Ella's hops lift her, a share of 1 in `ellaBounce`, and her
   * first and highest hop, in shares of it (`IslandStopButton.lift`,
   * `peak`). */
  lift: 40,
  peak: 0.28,

  /** How far the button's face and lip reach in `state`: a circle, swept
   * down by its lip; or, for Ella, a circle round her body's middle that
   * holds her ears too. */
  reach(state: StopState): [number, number] {
    return state === "ready" ? [0.64 * StopButton.ella, 0] : StopButton.footprint(state);
  },

  /** How far above its stop what is on it in `state` goes as it moves: the
   * top of Ella's highest hop. Buttons stay put. */
  rise(state: StopState): number {
    return state === "ready" ? StopButton.peak * StopButton.lift : 0;
  },

  /** Whether the button in `state` at `at` reaches into `rect` (left, top,
   * right, bottom), or within `margin` of it, Ella's hops and all. */
  hits(state: StopState, [x, y]: Point, [left, top, right, bottom]: [number, number, number, number], margin = 0): boolean {
    const [radius, lip] = StopButton.reach(state);
    const across = Math.max(0, Math.max(left - x, x - right));
    const down = Math.max(0, Math.max(top - (y + lip), y - StopButton.rise(state) - bottom));
    const far = radius + margin;
    return across * across + down * down < far * far;
  },

  /** About how big the tag on the learner's stop is, for its words: "Start
   * the lesson", "Start talking", "2 more talks". */
  tagSize(state: StopState): [number, number] {
    return [state === "ready" ? 108 : state === "waiting" ? 92 : 90, 24];
  },

  /** `offset`, from a stop to the middle of its tag `size` big, moved as far
   * as it takes the tag to keep 4 clear of the stop's button in `state`,
   * Ella's hops and all: straight out from the stop, or, where that would
   * take the tag's middle past `left` or `right` (the map's edges, from the
   * stop), straight up or down (`StopButton.clearTag`). */
  clearTag(
    offset: Point,
    state: StopState,
    [width, height]: [number, number],
    left = -Infinity,
    right = Infinity,
  ): Point {
    const length = Math.hypot(offset[0], offset[1]);
    if (length === 0) return offset;
    const push = (from: Point, step: Point): Point => {
      let at = from;
      for (let i = 0; i < 80; i++) {
        const box: [number, number, number, number] = [
          at[0] - width / 2,
          at[1] - height / 2,
          at[0] + width / 2,
          at[1] + height / 2,
        ];
        if (!StopButton.hits(state, [0, 0], box, 4)) break;
        at = [at[0] + step[0], at[1] + step[1]];
      }
      return at;
    };
    const out = push(offset, [offset[0] / length, offset[1] / length]);
    if (out[0] >= left && out[0] <= right) return out;
    return push([Math.min(Math.max(offset[0], left), right), offset[1]], [0, offset[1] < 0 ? -1 : 1]);
  },

  /** The tick, from the button's middle. */
  tick: new ArtPath().moveTo(-11.5, 0.5).lineTo(-3.5, 8.5).lineTo(12, -7.5),

  /** Paints a stop that is not the learner's at `at`: ahead, a
   * checkpoint stone (cut `stone` of the set, so neighbours differ); or
   * cleared, a disc of the island's colour with a tick. */
  paint(canvas: ArtCanvas, at: Point, color: string, deep: string, state: "ahead" | "cleared", stone = 0): void {
    if (state === "cleared") {
      const [x, y] = at;
      canvas.drawCircle([x, y + StopButton.clearedLip], StopButton.cleared, { color: hex(deep) });
      canvas.drawCircle(at, StopButton.cleared, { color: hex(color) });
      canvas.drawArc(
        { left: x - 24, top: y - 24, right: x + 24, bottom: y + 24 },
        Math.PI + Math.atan2(6, 23),
        Math.PI / 2 - Math.atan2(6, 23),
        false,
        { style: "stroke", strokeWidth: 3, strokeCap: "round", color: 0x38ffffff },
      );
      canvas.drawPath(StopButton.tick.shift(at), {
        style: "stroke",
        strokeWidth: 4.4,
        strokeCap: "round",
        strokeJoin: "round",
        color: 0xffffffff,
      });
      return;
    }
    TrailStonePaint.checkpoint.drawCheckpoint(canvas, at, stone, 2 * StopButton.ahead);
  },
};
