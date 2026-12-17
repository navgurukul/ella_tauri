/**
 * The Andaman Islands' scenery, from Ella Mobile's `andaman_scenery.dart`,
 * shape for shape. Map points, as its shoreline.
 */

import { ArtPath, rect, type Point } from "./path";
import { type ArtCanvas, gradient } from "./canvas";
import type { IslandScenery } from "./scenery";

const paths = new Map<string, ArtPath>();

function path(outline: string): ArtPath {
  let parsed = paths.get(outline);
  if (!parsed) {
    parsed = ArtPath.parse(outline);
    paths.set(outline, parsed);
  }
  return parsed;
}

function fillShape(canvas: ArtCanvas, color: number, outline: string): void {
  canvas.drawPath(path(outline), { color });
}

export function paintAndamanShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [52.0, 0x406fcbbf],
    [33.0, 0x6072cdba],
    [17.0, 0x7ca3e5cb],
    [5.0, 0xb4e8f7d7],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawPath(
    path(
      "M98 145 Q92 158 79 169 M75 175 Q67 187 52 199 " +
        "M43 213 Q37 226 37 236 M32 263 Q34 276 29 286 " +
        "M51 339 Q58 351 68 355 M103 411 Q115 424 132 427 " +
        "M327 401 Q333 413 319 427 M346 221 Q341 232 336 237",
    ),
    { style: "stroke", strokeWidth: 1.5, strokeCap: "round", strokeJoin: "round", color: 0x9af8fff5 },
  );
}

export function paintAndamanLand(canvas: ArtCanvas): void {
  canvas.drawRect(rect.ltwh(50, 0, 310, 452), {
    shader: gradient.linear([68, 198], [295, 213], [0xffffe6aa, 0xfff3cc88, 0xffb9c883], [0, 0.53, 1]),
  });
  fillShape(
    canvas,
    0xfff9e4ae,
    "M195 4 C157 48 134 91 147 119 C153 141 131 162 112 186 " +
      "C87 215 75 231 83 257 C97 295 77 312 96 333 C112 354 132 355 132 384 " +
      "Q133 411 169 423 L185 454 H59 V0Z",
  );
  fillShape(
    canvas,
    0xffc7d28b,
    "M202 0 H357 V256 Q307 265 304 286 C307 311 286 341 266 348 " +
      "Q234 360 209 338 C181 315 200 295 216 282 Q237 265 220 245 " +
      "Q198 221 214 200 C230 179 216 163 210 147 Q197 119 217 103 " +
      "C234 92 225 73 202 77 Q178 84 171 69 Q169 51 186 29Z",
  );
  fillShape(
    canvas,
    0xff8db47f,
    "M220 3 Q244 39 269 47 Q292 48 305 67 C323 86 312 96 326 119 " +
      "Q349 157 328 177 Q305 197 309 222 Q317 242 290 251 " +
      "Q261 256 257 235 Q253 222 274 201 Q296 175 279 158 " +
      "Q261 139 269 111 Q281 84 254 77 Q221 72 225 49Z",
  );
  fillShape(
    canvas,
    0xff62977b,
    "M257 15 Q271 34 294 49 Q332 62 329 89 Q326 105 342 129 " +
      "Q360 158 336 181 Q318 192 317 222 Q310 242 294 234 " +
      "Q280 227 292 205 Q313 180 309 168 Q305 151 319 139 " +
      "Q329 126 311 114 Q297 104 302 85 Q310 63 285 58 Q260 52 257 15Z",
  );
  fillShape(
    canvas,
    0xffa1bc7c,
    "M261 289 Q280 270 312 271 L287 351 Q258 381 254 402 " +
      "Q238 419 226 404 Q218 390 238 371 Q252 356 246 342 Q237 316 261 289Z " +
      "M266 396 Q288 381 311 395 L322 422 Q291 422 263 415Z",
  );

  for (const [x, y, scale] of [
    [287.0, 78.0, 0.83],
    [310.0, 86.0, 0.92],
    [277.0, 99.0, 0.68],
    [313.0, 163.0, 0.76],
    [327.0, 148.0, 0.64],
    [301.0, 189.0, 0.7],
    [288.0, 232.0, 0.7],
    [310.0, 228.0, 0.58],
    [254.0, 269.0, 1.0],
    [232.0, 290.0, 0.85],
    [271.0, 301.0, 0.72],
    [251.0, 329.0, 0.91],
    [289.0, 403.0, 0.62],
    [115.0, 300.0, 0.63],
    [224.0, 366.0, 0.62],
  ]) {
    palm(canvas, [x, y], scale);
  }
  for (const [x, y, width] of [
    [165.0, 101.0, 7.0],
    [175.0, 108.0, 3.0],
    [215.0, 210.0, 7.0],
    [214.0, 218.0, 3.0],
    [193.0, 266.0, 9.0],
    [202.0, 258.0, 4.0],
    [105.0, 278.0, 6.0],
    [111.0, 283.0, 3.0],
    [115.0, 329.0, 6.0],
    [176.0, 369.0, 7.0],
    [182.0, 363.0, 3.0],
    [174.0, 402.0, 6.0],
  ]) {
    canvas.drawOval(rect.centre([x, y], width, 2.6), { color: 0x65b88850 });
  }
}

function palm(canvas: ArtCanvas, at: Point, scale: number): void {
  canvas.save();
  canvas.translate(at[0], at[1]);
  canvas.scale(scale);
  canvas.drawOval(rect.ltwh(-8, -1, 28, 10), { color: 0x30735247 });
  fillShape(canvas, 0xff9b7652, "M2 4 Q3 -10 -5 -23 L-2 -25 Q8 -12 7 3Z");
  fillShape(
    canvas,
    0xff397d66,
    "M-3 -23 Q-17 -32 -25 -17 Q-15 -22 -6 -21 Q-19 -19 -19 -7 " +
      "Q-12 -15 -4 -20 Q3 -18 9 -8 Q12 -16 0 -22 " +
      "Q11 -24 19 -15 Q16 -29 0 -25 Q9 -32 14 -30 " +
      "Q4 -37 -3 -26 Q-7 -36 -17 -32 Q-9 -30 -3 -23Z",
  );
  fillShape(
    canvas,
    0xff70a970,
    "M-3 -24 Q-13 -32 -22 -20 Q-13 -25 -3 -24 " + "Q2 -33 11 -31 Q3 -28 -3 -24 Q7 -27 16 -20 Q7 -23 -3 -24Z",
  );
  canvas.restore();
}

/** The same group races across the map, the earned stamp and the lap recap.
 * Animated by `progress` (0 at rest, as the map draws it). */
export function paintAndamanHatchlings(canvas: ArtCanvas, progress: number, { portrait }: { portrait: boolean }): void {
  if (portrait) {
    fillShape(canvas, 0xff8fd9c9, "M0 0 H86 C83 23 73 34 53 56 C36 75 20 84 19 116 H0Z");
    fillShape(
      canvas,
      0xfffdf6d7,
      "M86 0 C83 23 73 34 53 56 C36 75 20 84 19 116 H16 " + "C17 86 33 72 50 54 C70 32 79 19 83 0Z",
    );
  }
  // Flipper marks lead from the dry sand toward the water.
  for (const [x, y, count] of [
    [135.0, 22.0, 3],
    [135.0, 66.0, 4],
    [102.0, 68.0, 4],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.rotate(-0.42);
    for (let i = 0; i < count; i++) {
      const dx = -i * 6.0;
      for (const dy of [-3.0, 3.0]) {
        canvas.drawOval(rect.centre([dx, dy], 4.6, 1.8), { color: 0x64a57953 });
      }
    }
    canvas.restore();
  }
  for (const [x, y, size, angle, travel, lag] of [
    [105.0, 36.0, 0.79, -2.06, 73.0, 0.12],
    [37.0, 90.0, 0.75, -2.04, 53.0, 0.0],
    [115.0, 78.0, 1.13, -2.04, 98.0, 0.21],
  ]) {
    const run = Math.min(1, Math.max(0, (progress - lag) / (1 - lag)));
    const at: Point = [x - travel * run, y + travel * 0.21 * run];
    if (run > 0.57 || x < 60) {
      const wake = path("M-6 5 Q-2 1 3 3 M-2 10 Q2 6 8 8");
      canvas.drawPath(wake.shift(at), {
        style: "stroke",
        strokeWidth: 1.25,
        strokeCap: "round",
        color: 0xb1ffffff,
      });
    }
    const paddle = progress === 0 ? 0.0 : Math.sin(run * Math.PI * 9) * 0.23;
    canvas.save();
    canvas.translate(at[0], at[1]);
    canvas.scale(size);
    canvas.rotate(angle);
    hatchling(canvas, paddle);
    canvas.restore();
  }
}

function hatchling(canvas: ArtCanvas, paddle: number): void {
  canvas.drawOval(rect.ltwh(-14, -9, 28, 33), { color: 0x3b415d4a });
  for (const side of [-1.0, 1.0]) {
    canvas.save();
    canvas.scale(side, 1);
    canvas.rotate(side * paddle);
    fillShape(
      canvas,
      0xff376b5d,
      "M6 -5 Q13 -10 20 -9 Q24 -8 21 -5 Q17 -2 15 3 Q12 7 8 6Z " + "M7 10 Q14 15 13 20 Q11 23 5 17Z",
    );
    fillShape(canvas, 0xff6a9b72, "M9 -4 Q16 -8 21 -8 Q18 -5 15 -4 Q12 -2 9 1Z M7 13 Q11 16 12 19 Q9 17 7 16Z");
    canvas.restore();
  }
  fillShape(canvas, 0xff376b5d, "M-3 15 Q0 24 4 17Z");
  fillShape(canvas, 0xff487c66, "M-6 -8 Q-8 -14 -5 -20 Q-2 -25 4 -23 Q9 -20 7 -15 Q6 -11 4 -8Z");
  fillShape(canvas, 0xff89b07f, "M-5 -18 Q-2 -23 4 -21 Q5 -20 5 -18 Q0 -20 -5 -17Z");
  canvas.drawCircle([-4.3, -17], 1.15, { color: 0xff253f38 });
  canvas.drawCircle([5, -17], 1.15, { color: 0xff253f38 });
  fillShape(
    canvas,
    0xff2c5c51,
    "M0 -12 C12 -12 14 0 10 9 C8 16 3 20 0 20 C-7 20 -12 11 -12 4 Q-13 -10 0 -12Z",
  );
  fillShape(canvas, 0xff73906a, "M0 -10 C9 -10 12 -2 9 7 Q7 14 0 17 Q-9 13 -10 4 Q-11 -7 0 -10Z");
  fillShape(
    canvas,
    0xff4a7862,
    "M0 -9 L5 -5 L4 2 L0 5 L-5 2 L-5 -5Z M0 7 L4 4 L7 9 L4 14 L0 16 L-5 13 L-7 9 L-4 4Z",
  );
  fillShape(canvas, 0xff91a87a, "M-8 -4 L-6 -6 L-6 2 L-9 5 Q-10 -1 -8 -4Z M6 -5 Q9 -4 9 3 L6 2Z");
}

export const andamanScenery: IslandScenery = {
  shallows: paintAndamanShallows,
  ground: paintAndamanLand,
  landmark: (canvas) => paintAndamanHatchlings(canvas, 0, { portrait: false }),
};
