import { describe, expect, it } from "vitest";
import { LOOKS, Trail } from "../islandLook";
import { ArtCanvas, DartRandom, cssColor, lerpColor, withAlpha } from "./canvas";
import { ArtPath, apply, multiply, parseSvgPath, rect } from "./path";
import { FOOTBRIDGES, paintLand, paintTrail, stoneDistances } from "./scenery";
import { StopButton, TrailStonePaint } from "./trailStone";

describe("paths", () => {
  it("reads SVG path data absolute, every command made a move, line or curve", () => {
    const path = parseSvgPath("M10 10 h5 v5 H10 l-2 -2 q1 -1 2 0 t2 0 c1 1 2 1 3 0 s2 -1 3 0 Z");
    expect(path.toSvg()).toBe("M10 10L15 10L15 15L10 15L8 13Q9 12 10 13Q11 14 12 13C13 14 14 14 15 13C16 12 17 12 18 13Z");
  });

  it("keeps a moveto's further pairs as lines, as SVG does", () => {
    expect(parseSvgPath("M0 0 10 0 10 10z").toSvg()).toBe("M0 0L10 0L10 10Z");
    expect(parseSvgPath("m5 5 1 0").toSvg()).toBe("M5 5L6 5");
  });

  it("turns an arc into curves that end where the arc does", () => {
    const path = parseSvgPath("M0 0 A10 10 0 0 1 20 0");
    const last = path.segments[path.segments.length - 1];
    expect(last.k).toBe("C");
    if (last.k === "C") expect(last.p).toEqual([20, 0]);
    // A half circle over the top of its chord reaches 10 above it.
    expect(path.getBounds().top).toBeLessThan(-9);
  });

  it("tells what is inside, by its fill rule", () => {
    const ring = new ArtPath().addRect(rect.ltwh(0, 0, 10, 10)).addRect(rect.ltwh(3, 3, 4, 4));
    expect(ring.contains([1, 1])).toBe(true);
    expect(ring.contains([5, 5])).toBe(true);
    ring.evenOdd = true;
    expect(ring.contains([5, 5])).toBe(false);
    expect(ring.contains([11, 5])).toBe(false);
  });

  it("measures an outline and finds the point along it", () => {
    const [metric] = new ArtPath().moveTo(0, 0).lineTo(30, 0).lineTo(30, 40).metrics();
    expect(metric.length).toBeCloseTo(70, 5);
    expect(metric.tangentAt(50).position[0]).toBeCloseTo(30, 5);
    expect(metric.tangentAt(50).position[1]).toBeCloseTo(20, 5);
  });

  it("moves a path's points, curves and all", () => {
    expect(parseSvgPath("M0 0 Q5 5 10 0").shift([2, 3]).toSvg()).toBe("M2 3Q7 8 12 3");
  });
});

describe("the canvas", () => {
  it("records each mark where the canvas stood, as Flutter's transforms compose", () => {
    const canvas = new ArtCanvas();
    canvas.translate(10, 0);
    canvas.save();
    canvas.scale(2);
    canvas.rotate(Math.PI / 2);
    canvas.drawShape(0xff112233, "M1 0 L0 0Z");
    canvas.restore();
    canvas.drawShape(0x80ffffff, "M0 0 L1 1Z");
    const [turned, plain] = canvas.marks;
    const [x, y] = apply(turned.transform, [1, 0]);
    expect(x).toBeCloseTo(10, 9);
    expect(y).toBeCloseTo(2, 9);
    expect(plain.transform).toEqual([1, 0, 0, 1, 10, 0]);
    expect(cssColor(turned.paint.color!)).toBe("#112233");
    expect(cssColor(plain.paint.color!)).toBe("rgba(255,255,255,0.502)");
  });

  it("keeps the clips in force with each mark, until restored", () => {
    const canvas = new ArtCanvas();
    canvas.save();
    canvas.clipRect(rect.ltwh(0, 0, 5, 5));
    canvas.drawCircle([1, 1], 1, { color: 0xff000000 });
    canvas.restore();
    canvas.drawCircle([1, 1], 1, { color: 0xff000000 });
    expect(canvas.marks[0].clips).toHaveLength(1);
    expect(canvas.marks[1].clips).toHaveLength(0);
  });

  it("composes transforms in the order a canvas applies them", () => {
    const m = multiply([1, 0, 0, 1, 5, 0], [2, 0, 0, 2, 0, 0]);
    expect(apply(m, [1, 1])).toEqual([7, 2]);
  });

  it("blends colours as Flutter does", () => {
    expect(lerpColor(0xff000000, 0xffffffff, 0.5)).toBe(0xff808080);
    expect(withAlpha(0xff123456, 0)).toBe(0x00123456);
  });
});

describe("Dart's Random", () => {
  it("gives the same run of numbers for the same seed, each in range", () => {
    const a = new DartRandom(41);
    const b = new DartRandom(41);
    const run = Array.from({ length: 20 }, () => a.nextDouble());
    expect(Array.from({ length: 20 }, () => b.nextDouble())).toEqual(run);
    expect(run.every((v) => v >= 0 && v < 1)).toBe(true);
    expect(new DartRandom(18).nextDouble()).not.toBe(run[0]);
    const c = new DartRandom(7);
    for (let i = 0; i < 50; i++) {
      const v = c.nextInt(6);
      expect(v).toBeGreaterThanOrEqual(0);
      expect(v).toBeLessThan(6);
    }
  });
});

describe("the trail", () => {
  const look = LOOKS[0];
  const trail = new Trail(look);
  const seats = trail.seats(look, look.stopHeights.length);
  const stops = seats.map((seat) => trail.at(seat));

  it("lays its stones on the island, clear of every stop", () => {
    const coast = ArtPath.parse(look.shore);
    const stones = stoneDistances(look, trail, stops);
    expect(stones.length).toBeGreaterThan(10);
    for (const s of stones) {
      const at = trail.at(s);
      expect(TrailStonePaint.fitsOn(coast, at)).toBe(true);
      for (const [x, y] of stops) expect(StopButton.crowds([at[0] - x, at[1] - y])).toBe(false);
    }
    // In order down the trail.
    expect([...stones].sort((a, b) => a - b)).toEqual(stones);
  });

  it("keeps its stones off a footbridge's deck", () => {
    const maldives = LOOKS.find((each) => each.name === "Maldives")!;
    const deck = FOOTBRIDGES.Maldives;
    const path = new Trail(maldives);
    const points = path.seats(maldives, maldives.stopHeights.length).map((seat) => path.at(seat));
    for (const s of stoneDistances(maldives, path, points)) {
      const [x, y] = path.at(s);
      expect(x >= deck.left - 9 && x < deck.right + 9 && y >= deck.top - 9 && y < deck.bottom + 9).toBe(false);
    }
  });

  it("lights its stones in the island's colours up to where the learner has come", () => {
    const states = ["cleared", "current", "ahead", "ahead"] as const;
    const none = paintTrail(look, 0, trail, stops, [...states], -1);
    const some = paintTrail(look, 0, trail, stops, [...states], seats[1]);
    const walkedBevel = TrailStonePaint.walked(look.color, look.deep);
    expect(walkedBevel).toBe(TrailStonePaint.walked(look.color, look.deep));
    const fills = (marks: typeof none) => new Set(marks.map((mark) => mark.paint.color));
    expect(fills(some)).not.toEqual(fills(none));
  });

  it("draws a checkpoint stone for a stop ahead and a disc with a tick for one cleared", () => {
    const ahead = paintTrail(look, 0, trail, [stops[0]], ["ahead"], -1);
    const cleared = paintTrail(look, 0, trail, [stops[0]], ["cleared"], -1);
    expect(cleared.some((mark) => mark.paint.style === "stroke" && mark.paint.color === 0xffffffff)).toBe(true);
    expect(ahead.some((mark) => mark.paint.style === "stroke")).toBe(false);
  });
});

describe("Sri Lanka's scenery", () => {
  it("draws its shallows under the coast, and its ground clipped to it", () => {
    const { under, over } = paintLand(LOOKS[0]);
    expect(under.length).toBeGreaterThan(0);
    expect(over.length).toBeGreaterThan(0);
    // The ground is clipped to the coast; the palms and bridge stand free.
    expect(over[0].clips).toHaveLength(1);
    expect(over[over.length - 1].clips).toHaveLength(0);
    for (const mark of [...under, ...over]) expect(mark.d).not.toMatch(/NaN/);
  });
});

describe("every island's scenery", () => {
  it("is Mobile's for each island on the route: shallows, ground and landmark, all in its own colours", () => {
    for (const look of LOOKS) {
      const { under, over } = paintLand(look);
      expect(under.length, look.name).toBeGreaterThan(0);
      expect(over.length, look.name).toBeGreaterThan(10);
      for (const mark of [...under, ...over]) {
        expect(mark.d, look.name).not.toMatch(/NaN|Infinity/);
        // Every mark has its own colour or gradient: none falls back to black.
        expect(mark.paint.color !== undefined || mark.paint.shader !== undefined, look.name).toBe(true);
      }
      const trail = new Trail(look);
      const seats = trail.seats(look, look.stopHeights.length);
      expect(stoneDistances(look, trail, seats.map((seat) => trail.at(seat))).length, look.name).toBeGreaterThan(5);
    }
  });
});
