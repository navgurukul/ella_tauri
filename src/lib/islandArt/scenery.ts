/**
 * How one island is laid out on the map, as Ella Mobile's map paints it
 * (`_TidePainter` and `_LandPainter` in `island_map.dart`, with
 * `paintIslandShallows`, `paintIslandBank`, `paintIslandFootbridge` and
 * `paintIslandLandmark` in `island_landmark.dart`): its shallows under the
 * coast, its ground clipped to the coast, what stands on its bank, its
 * footbridge and landmark, and the stones of its trail and stops.
 */

import type { IslandLook } from "../islandLook";
import { Trail } from "../islandLook";
import { ArtCanvas, type Mark } from "./canvas";
import { ArtPath, rect, type Point, type Rect } from "./path";
import { StopButton, TrailStonePaint, type StopState } from "./trailStone";
import { SCENERY } from "./islands";

/** What an island's own painters draw, each in map points. */
export interface IslandScenery {
  /** Shallows and reefs under the shoreline (`paintIslandShallows`). */
  shallows?(canvas: ArtCanvas, shore: ArtPath): void;
  /** Its ground, clipped to the coast by the caller (`paintIslandBank`). */
  ground?(canvas: ArtCanvas): void;
  /** What stands on the bank and may overhang it, unclipped. */
  bank?(canvas: ArtCanvas): void;
  /** Its landmark, with the canvas moved to the landmark's box. */
  landmark?(canvas: ArtCanvas, bounds: Rect): void;
  /** Its footbridge across `deck`; a plank bridge where not its own. */
  footbridge?(canvas: ArtCanvas, deck: Rect): void;
}

/** Each island's landmark box (`IslandLandmark`) and what it shows. */
export const LANDMARKS: Record<string, { bounds: Rect; description: string }> = {
  "Sri Lanka": { bounds: rect.ltwh(56, 130, 113, 78), description: "Nine Arch Bridge in Sri Lanka’s tea hills" },
  Maldives: { bounds: rect.ltwh(65, 147, 112, 78), description: "A manta ray swimming over a coral reef" },
  Mauritius: { bounds: rect.ltwh(51, 130, 84, 77), description: "The coloured earth at Chamarel" },
  Madagascar: { bounds: rect.ltwh(64, 158, 98, 80), description: "The Avenue of the Baobabs" },
  Venice: { bounds: rect.ltwh(47, 153, 112, 76), description: "A gondola on a Venetian canal" },
  Greenland: { bounds: rect.ltwh(45, 148, 111, 91), description: "Icebergs in the Ilulissat Icefjord" },
  "Great Britain": { bounds: rect.ltwh(57, 151, 105, 86), description: "" },
  Iceland: { bounds: rect.ltwh(60, 151, 94, 88), description: "" },
  Manhattan: { bounds: rect.ltwh(34, 164, 100, 91), description: "" },
  Jamaica: { bounds: rect.ltwh(47, 128, 124, 97), description: "" },
  "Galápagos": { bounds: rect.ltwh(184, 131, 133, 99), description: "" },
  Hawaii: { bounds: rect.ltwh(40, 117, 148, 118), description: "" },
  "New Zealand": { bounds: rect.ltwh(51, 94, 122, 87), description: "" },
  Japan: { bounds: rect.ltwh(45, 101, 143, 97), description: "" },
  Komodo: { bounds: rect.ltwh(202, 101, 144, 96), description: "" },
  Singapore: { bounds: rect.ltwh(45, 101, 144, 97), description: "" },
  Andaman: { bounds: rect.ltwh(45, 138, 138, 116), description: "" },
};

/** The islands with a footbridge, and its deck (`IslandLook.footbridge`). */
export const FOOTBRIDGES: Record<string, Rect> = {
  Maldives: rect.ltrb(239, 223, 261, 274),
  Venice: rect.ltrb(209, 248, 235, 295),
  "New Zealand": rect.ltrb(220, 172, 252, 200),
};

/** How far the trail's stones keep from a footbridge's deck. */
const DECK_MARGIN = 9;

/** The tide round the coast (`_TidePainter`): strokes along the shoreline,
 * under the land, each `[width, swell, colour]` — a width that swells by
 * `swell` and back each 9.2 s. */
export function tideOf(name: string): Array<[number, number, string]> {
  if (name === "Sri Lanka") {
    return [
      [30, 2, "rgba(177,221,215,0.427)"],
      [18, 1, "rgba(179,225,217,0.702)"],
      [8, 0, "#C1E8DF"],
      [3.5, 0, "#F3F9E7"],
    ];
  }
  return [
    [5.5, 0.8, "rgba(160,200,175,0.667)"],
    [2, 0, "rgba(236,240,202,0.855)"],
  ];
}

export function coastOf(look: IslandLook): ArtPath {
  return ArtPath.parse(look.shore);
}

/** What is drawn under the coast, and what over it, for `look`. */
export function paintLand(look: IslandLook): { under: Mark[]; over: Mark[] } {
  const scenery = SCENERY[look.name];
  const coast = coastOf(look);
  const under = new ArtCanvas();
  scenery?.shallows?.(under, coast);
  const over = new ArtCanvas();
  if (scenery?.ground) {
    over.save();
    over.clipPath(coast);
    scenery.ground(over);
    over.restore();
  }
  scenery?.bank?.(over);
  const deck = FOOTBRIDGES[look.name];
  if (deck) {
    if (scenery?.footbridge) scenery.footbridge(over, deck);
    else plankBridge(over, deck);
  }
  const landmark = LANDMARKS[look.name];
  if (scenery?.landmark && landmark) {
    over.save();
    over.translate(landmark.bounds.left, landmark.bounds.top);
    scenery.landmark(over, landmark.bounds);
    over.restore();
  }
  return { under: under.marks, over: over.marks };
}

/** Mobile's footbridge where an island has none of its own: boards on a
 * dark frame, over its shadow. */
function plankBridge(canvas: ArtCanvas, deck: Rect): void {
  canvas.drawRect(rect.shift(deck, [2, 3]), { color: 0x36575b55 });
  canvas.drawRect({ left: deck.left + 1, top: deck.top + 1, right: deck.right - 1, bottom: deck.bottom - 1 }, { color: 0xff83674f });
  const boards = 7;
  const step = rect.height(deck) / boards;
  for (let i = 0; i < boards; i++) {
    canvas.drawRRect(
      rect.ltwh(deck.left, deck.top + i * step, rect.width(deck), step - 1),
      1,
      { color: i % 2 === 0 ? 0xffd7b184 : 0xffc8a177 },
    );
  }
}

/** Where along the trail its stones lie: each stretch of open ground,
 * clear of the stops, the footbridge and the shore, filled evenly
 * (`IslandSpot._stoneDistances`). */
export function stoneDistances(look: IslandLook, trail: Trail, stops: Point[]): number[] {
  const stride = 18;
  const coast = coastOf(look);
  const deck = FOOTBRIDGES[look.name];
  const inDeck = ([x, y]: Point) =>
    deck !== undefined &&
    x >= deck.left - DECK_MARGIN &&
    x < deck.right + DECK_MARGIN &&
    y >= deck.top - DECK_MARGIN &&
    y < deck.bottom + DECK_MARGIN;
  const result: number[] = [];
  let start: number | null = null;
  for (let s = 0; s < trail.length + 2; s += 2) {
    const at = trail.at(s);
    if (
      s < trail.length &&
      !inDeck(at) &&
      TrailStonePaint.fitsOn(coast, at) &&
      !stops.some(([x, y]) => StopButton.crowds([at[0] - x, at[1] - y]))
    ) {
      start ??= s;
      continue;
    }
    if (start === null) continue;
    const end = s - 2;
    const length = end - start;
    if (length >= 8) {
      // Leave three points at each end, then spread any spare room evenly.
      const intervals = Math.round((length - 6) / stride);
      if (intervals === 0) {
        result.push((start + end) / 2);
      } else {
        for (let i = 0; i <= intervals; i++) result.push(start + 3 + ((length - 6) * i) / intervals);
      }
    }
    start = null;
  }
  return result;
}

// Cross-trail offset in points and tilt in degrees. A different cycle from
// the four outlines keeps neighbouring stretches from looking tiled.
const STONE_POSES: Array<[number, number]> = [
  [-1.0, -9.0],
  [0.5, 6.0],
  [1.5, -3.0],
  [-0.5, 11.0],
  [0.0, -6.0],
];

/** The trail's stones, lit in the island's colours as far as `lit`, and the
 * stops that are not the learner's: checkpoint stones ahead, discs
 * cleared. `index` is the island's place on the route. */
export function paintTrail(
  look: IslandLook,
  index: number,
  trail: Trail,
  stops: Point[],
  states: StopState[],
  lit: number,
): Mark[] {
  const canvas = new ArtCanvas();
  const walked = TrailStonePaint.walked(look.color, look.deep);
  stoneDistances(look, trail, stops).forEach((s, k) => {
    const at = trail.at(s);
    // A rock tucked under a stop would leave only a sliver at its rim.
    if (
      stops.some(([x, y], j) =>
        StopButton.covers(states[j], [at[0] - x, at[1] - y], StopButton.trailMargin),
      )
    ) {
      return;
    }
    const across = trail.angle(s) - Math.PI / 2;
    const [side, tilt] = STONE_POSES[(k + index * 2) % STONE_POSES.length];
    const place: Point = [at[0] + side * Math.cos(across), at[1] + side * Math.sin(across)];
    const turn = across * 0.55 + (tilt * Math.PI) / 180;
    (s <= lit ? walked : TrailStonePaint.ahead).draw(canvas, place, turn, k + index);
  });
  stops.forEach((at, k) => {
    const state = states[k];
    if (state === "ahead" || state === "cleared") {
      StopButton.paint(canvas, at, look.color, look.deep, state, k + index);
    }
  });
  return canvas.marks;
}
