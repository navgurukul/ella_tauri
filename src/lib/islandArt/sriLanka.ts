/**
 * Sri Lanka's scenery, from Ella Mobile's `sri_lanka_scenery.dart` and
 * `nine_arch_bridge.dart`, shape for shape. Map points, as its shoreline.
 */

import { ArtPath } from "./path";
import { type ArtCanvas, fill } from "./canvas";

// Map coordinates. The coast, terrain and landmark share the same scale in
// the Home window, the open map and the miniature crossing illustration.

/** Shallow sandbanks and the little islands off the northern peninsula. */
export function paintSriLankaSea(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffb3dfda,
    "M58 49 C70 36 82 40 95 34 Q108 30 112 34 Q117 43 99 49 " +
      "Q87 51 77 55 Q62 61 56 56 Q54 53 58 49Z " +
      "M90 65 Q98 57 109 58 Q123 57 124 62 Q125 66 110 72 " +
      "Q95 80 86 74 Q82 70 90 65Z",
  );
  canvas.drawShape(
    0xffffedd0,
    "M66 48 Q74 42 81 44 Q88 44 93 41 Q101 38 103 41 " +
      "Q99 47 91 48 Q78 48 70 52 Q65 53 66 48Z " +
      "M94 67 Q101 61 109 62 Q117 60 116 64 Q112 68 103 69 Q93 74 92 71Z",
  );
  canvas.drawShape(
    0xffa8c697,
    "M70 47 Q77 42 83 45 Q89 45 97 42 Q94 46 88 46 Q78 46 72 49Z " + "M98 66 Q104 61 111 63 Q108 66 98 68Z",
  );
  // The broad swells break into short white strokes in the open water.
  for (const [x, y, scale] of [
    [30.0, 105.0, 0.86],
    [275.0, 38.0, 0.75],
    [318.0, 97.0, 1.12],
    [6.0, 224.0, 0.64],
    [345.0, 235.0, 0.8],
    [17.0, 378.0, 0.85],
    [301.0, 434.0, 1.0],
    [111.0, 459.0, 0.62],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    canvas.drawShape(0xb6ffffff, "M0 3 Q7 4 13 1 Q18 -1 22 1 Q27 3 34 1 Q29 6 22 4 " + "Q18 2 14 4 Q7 7 0 4Z");
    canvas.drawShape(0xffacdad6, "M10 10 Q16 11 22 8 Q25 7 28 8 Q24 10 20 11 Q14 13 10 10Z");
    canvas.restore();
  }
}

/** The inland slope ends in a ribbon of warm sand. All these shapes are
 * clipped to the coast by the caller, including the broad rows of tea. */
export function paintSriLankaTerrain(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffc9e1a9,
    "M119 41 Q167 46 177 66 Q188 89 175 110 Q164 132 144 139 " +
      "Q130 142 124 160 L61 210 L48 155Z " +
      "M242 202 Q277 167 286 126 L323 144 L348 279 Q328 301 299 305 " +
      "Q268 310 239 299 Q219 293 198 296 Q221 284 240 267 Q269 243 242 202Z " +
      "M34 273 Q85 257 94 274 Q105 289 87 307 Q72 325 85 348 " +
      "Q99 375 158 382 Q183 386 198 406 Q218 433 251 433 L245 459 L88 442 L28 355Z",
  );
  canvas.drawShape(
    0xffb5d6a2,
    "M61 228 Q72 211 90 207 Q119 201 137 213 Q151 220 168 218 " +
      "Q158 230 133 230 Q104 229 90 244 Q72 264 45 263Z " +
      "M261 277 Q284 270 300 248 Q316 222 335 221 L352 280 " +
      "Q323 296 292 292 Q272 288 254 299 Q243 306 226 304 Q241 292 261 277Z " +
      "M66 354 Q102 349 128 370 Q147 386 166 391 Q149 394 127 384 " +
      "Q101 372 78 378Z",
  );
  canvas.drawShape(
    0xff98c997,
    "M267 279 Q288 273 304 253 Q320 231 333 233 L347 256 " +
      "Q322 258 307 270 Q292 282 267 284Z " +
      "M276 288 Q297 283 314 270 Q329 258 347 259 L346 267 " +
      "Q331 265 315 277 Q300 289 276 291Z " +
      "M79 237 Q94 217 120 218 Q140 220 149 215 Q137 225 119 224 " +
      "Q99 222 79 237Z",
  );
  canvas.drawShape(
    0xfff6e8bc,
    "M126 9 Q166 1 196 0 Q220 15 243 64 Q224 48 217 36 " +
      "Q204 15 193 12 Q179 7 166 11 Q147 17 124 18Z " +
      "M68 182 Q69 194 66 204 Q51 235 56 257 Q46 280 52 303 " +
      "Q55 320 62 330 Q67 347 63 359 Q50 351 42 321 L32 263Z " +
      "M291 135 Q307 160 306 179 Q308 206 326 231 Q349 269 345 294 " +
      "Q342 311 352 326 Q352 379 307 410 Q282 421 260 443 " +
      "Q210 463 182 452 Q139 442 112 419 Q150 435 172 434 " +
      "Q188 433 200 438 Q211 440 229 428 Q249 420 265 412 " +
      "Q286 406 293 395 Q305 378 316 373 Q331 358 328 340 " +
      "Q324 326 328 310 Q330 297 324 278 Q319 262 319 248 " +
      "Q318 234 309 216 Q295 184 297 168 Q296 149 291 135Z",
  );
  canvas.drawShape(
    0xfffff1d0,
    "M276 406 Q291 402 301 388 Q310 377 318 374 Q310 389 303 396 " +
      "Q292 406 276 408Z M142 430 Q167 436 181 435 Q194 434 199 439 " +
      "Q188 437 178 439 Q160 439 142 430Z",
  );
  // A narrow lagoon follows the eastern beach.
  canvas.drawShape(
    0xff9ccfc4,
    "M304 206 Q309 220 314 228 Q321 241 319 257 Q318 266 322 276 " +
      "Q315 269 314 258 Q316 241 309 229 Q303 217 304 206Z",
  );
  canvas.drawShape(0xffe5f1cf, "M309 226 Q317 238 317 246 Q317 251 316 257 Q315 245 313 239Z");
  // Tea hedges follow the slope in short planted rows.
  for (const [x, y] of [
    [294.0, 248.0],
    [288.0, 254.0],
    [280.0, 259.0],
    [303.0, 254.0],
    [297.0, 261.0],
    [289.0, 267.0],
    [281.0, 271.0],
    [113.0, 357.0],
    [121.0, 361.0],
    [129.0, 365.0],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.drawShape(0xffa2c78c, "M-4 1 Q-5 -2 -2 -2 Q-1 -5 1 -4 Q3 -4 3 -2 Q6 -2 5 0 " + "Q3 2 -2 2Z");
    canvas.restore();
  }
}

function palm(canvas: ArtCanvas, x: number, y: number, scale: number): void {
  canvas.save();
  canvas.translate(x, y);
  canvas.scale(scale);
  canvas.drawShape(0x3b648669, "M-7 2 Q-2 -2 13 -2 Q23 -1 19 1 Q7 6 -7 4Z");
  canvas.drawShape(0xffa67a56, "M-3 2 Q4 -15 0 -30 L3 -30 Q10 -12 3 3Z");
  canvas.drawShape(0xffe3b27a, "M-2 0 Q2 -9 3 -20 Q5 -13 1 1Z");
  canvas.drawShape(
    0xff417e70,
    "M1 -29 Q-12 -38 -24 -26 Q-22 -38 -10 -38 Q-20 -43 -24 -40 " +
      "Q-13 -51 0 -35 Q4 -49 16 -49 Q9 -45 6 -35 " +
      "Q21 -42 28 -30 Q17 -35 6 -30 Q21 -32 23 -16 Q14 -25 3 -28 " +
      "Q-7 -24 -10 -14 Q-15 -26 -2 -31Z",
  );
  canvas.drawShape(
    0xff81b78e,
    "M-24 -26 Q-16 -42 0 -33 Q-14 -37 -24 -26Z " +
      "M1 -32 Q6 -44 16 -49 Q11 -48 8 -41Z M5 -31 Q17 -41 27 -31 " +
      "Q17 -36 5 -31Z M4 -29 Q18 -30 22 -18 Q13 -27 4 -29Z",
  );
  canvas.restore();
}

/** The palms and southern lighthouse rise above the edge of the beach. */
export function paintSriLankaCoast(canvas: ArtCanvas): void {
  palm(canvas, 156, 64, 0.5);
  palm(canvas, 264, 359, 0.77);
  palm(canvas, 307, 359, 0.5);
  palm(canvas, 83, 333, 0.58);
  canvas.save();
  canvas.translate(274, 345);
  // The octagonal body has a warm sunlit face and a lilac-grey return.
  canvas.drawShape(0x466b8065, "M-1 40 Q9 36 21 37 L37 39 Q21 45 4 43Z");
  canvas.drawShape(0xffc8b4a2, "M1 36 L12 32 L20 35 L19 40 L7 42 L0 40Z");
  canvas.drawShape(0xffffeacc, "M3 38 L7 9 L14 8 L17 36 L11 39Z");
  canvas.drawShape(0xffcdbfc6, "M11 38 L11 10 L15 9 L18 36Z");
  canvas.drawShape(0xff645c70, "M6 8 L16 7 L17 10 L6 12Z M6 1 L8 1 L8 7 L6 8Z M14 0 L16 0 L16 6 L14 7Z");
  canvas.drawShape(0xfff6cf8f, "M8 1 L14 0 L14 6 L8 7Z");
  canvas.drawShape(0xff88697f, "M4 1 L9 -4 L11 -6 L13 -4 L18 0 L17 2 L5 3Z");
  canvas.drawShape(0xff8d8591, "M8 20 Q9 18 10 20 L10 23 L8 23Z M7 33 Q8 30 10 32 L10 38 L7 38Z");
  canvas.restore();
}

// Nine Arch Bridge -----------------------------------------------------------

/** Ella's Nine Arch Bridge, in a 126 × 87 map illustration. The piers grow
 * wider toward the viewer as the track curves down the valley. */
export function paintNineArchBridge(canvas: ArtCanvas): void {
  for (const [color, d] of TEA_VALLEY) canvas.drawShape(color, d);

  // The far face is visible inside each opening and down the end pier.
  canvas.save();
  canvas.translate(1.6, 2.2);
  canvas.drawPath(viaduct(), fill(0xff78515d));
  canvas.restore();
  canvas.drawPath(viaduct(), fill(0xffd59162));
  canvas.drawShape(0xffffd49c, "M4 46 Q63 17 122 21 L122 24 Q63 21 4 50Z");
  canvas.drawShape(0xff805868, "M4 45 Q63 16 122 20 L122 21.5 Q64 19 4 47Z");
  // Two little blue carriages follow the grade of the single railway line.
  for (const [x, angle] of [
    [51.0, -0.27],
    [66.4, -0.21],
  ]) {
    canvas.save();
    canvas.translate(x, deckY(x) - 1.7);
    canvas.rotate(angle);
    canvas.drawRRect({ left: -7.2, top: -6.7, right: 7.2, bottom: 0 }, 1.3, fill(0xff65588e));
    canvas.drawRRect({ left: -7, top: -7, right: 7, bottom: -5.3 }, 0.8, fill(0xff9b90cb));
    canvas.drawShape(0xffeae9fb, "M-5.5 -4.6h2.1v2.1h-2.1Z M-1.8 -4.6h2.2v2.1h-2.2Z " + "M2.1 -4.6h2.8v2.1H2.1Z");
    canvas.restore();
  }

  for (const [color, d] of NEAR_BANK) canvas.drawShape(color, d);
}

// Asymmetric hill silhouettes keep the viaduct open to the map around it.
const TEA_VALLEY: Array<[number, string]> = [
  [
    0xffa5cdb0,
    "M4 48 Q10 36 20 34 Q26 32 35 23 Q45 13 54 17 " +
      "Q66 23 71 21 Q77 19 86 8 Q93 0 99 4 Q105 7 111 17 " +
      "Q118 29 123 33 Q123 51 109 59 Q80 70 40 68 Q15 66 4 48Z",
  ],
  [
    0xff72a88c,
    "M40 42 Q54 36 67 30 Q78 24 87 13 Q94 5 96 5 " +
      "Q92 13 94 17 Q87 25 88 30 Q97 25 100 20 " +
      "Q101 27 108 30 Q115 32 120 36 L112 54 L72 64Z",
  ],
  [
    0xff4c8978,
    "M4 53 Q11 44 21 44 Q35 44 46 37 Q58 30 69 32 " +
      "Q88 36 100 29 Q110 24 119 29 Q126 33 123 43 " +
      "Q121 55 106 63 Q87 70 72 76 Q56 81 37 78 Q14 75 4 62Z",
  ],
  [
    0xff6fac88,
    "M7 52 Q17 46 29 47 Q42 46 53 40 Q44 48 32 50 Q16 50 7 55Z " +
      "M11 57 Q27 54 38 54 Q52 54 65 46 Q56 55 40 57 Q23 56 11 60Z " +
      "M20 64 Q36 62 48 62 Q62 61 76 52 Q66 62 51 65 Q38 65 20 67Z " +
      "M86 56 Q98 43 116 40 Q107 44 99 49 Q92 54 86 57Z",
  ],
];

const PIER_CENTERS = [7, 26, 44, 60, 74, 86, 96, 105, 113, 120];

function deckY(x: number): number {
  const t = (x - 7) / 113;
  return 46 - 50 * t + 27 * t * t;
}

function footY(x: number): number {
  const t = (x - 7) / 113;
  return deckY(x) + 23 + 59 * t * (1 - t) - 12 * t;
}

let builtViaduct: ArtPath | null = null;

function viaduct(): ArtPath {
  if (builtViaduct) return builtViaduct;
  const path = new ArtPath().moveTo(5, 47).quadraticBezierTo(64, 20, 122, 23).lineTo(122, footY(122));
  for (let i = PIER_CENTERS.length - 1; i > 0; i--) {
    const near = PIER_CENTERS[i - 1];
    const far = PIER_CENTERS[i];
    const span = far - near;
    const left = near + span * 0.12;
    const right = far - span * 0.12;
    const middle = (left + right) / 2;
    const crown = deckY(middle) + 3.4 + span * 0.1;
    const spring = crown + span * 0.54;
    path
      .lineTo(right - 0.5, footY(right))
      .lineTo(right, spring - 0.5)
      .cubicTo(right, crown + 1, middle + 1, crown - 0.5, middle, crown)
      .cubicTo(left + 1, crown + 1, left, spring - 2, left, spring + 1)
      .lineTo(left + 0.5, footY(left));
  }
  builtViaduct = path.lineTo(5, footY(5)).close();
  return builtViaduct;
}

const NEAR_BANK: Array<[number, string]> = [
  [
    0xff4b8a75,
    "M1 62 Q7 56 13 62 Q16 65 21 65 Q29 63 34 69 Q40 67 46 72 " +
      "Q53 77 65 76 Q80 74 88 69 Q78 77 66 79 Q39 86 19 78 " +
      "Q10 75 3 71 Q0 68 1 62Z " +
      "M115 34 Q117 30 120 31 Q125 32 124 36 Q124 40 117 43 " +
      "Q112 45 110 44 Q113 40 115 34Z",
  ],
  [
    0xff81b98e,
    "M2 64 Q7 60 12 65 Q6 63 2 67Z " +
      "M6 69 Q14 65 20 69 Q27 68 32 72 Q24 70 20 72 Q12 69 6 72Z " +
      "M16 76 Q25 72 34 75 Q40 73 47 77 Q41 76 36 78 Q25 75 19 78Z",
  ],
];
