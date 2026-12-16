/**
 * Venice's scenery, from Ella Mobile's `venice_scenery.dart`, shape for
 * shape. Map points, as its shoreline.
 */

import type { ArtCanvas, Color } from "./canvas";
import { rect, type ArtPath, type Rect } from "./path";
import type { IslandScenery } from "./scenery";

/** The lagoon washes round the masonry quays. Keep the canal blue between them. */
export function paintVeniceLagoon(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [19.0, 0xffadd3db],
    [7.0, 0xffc6e7e4],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xffa3cbd8,
    "M6 233 Q26 214 54 229 Q70 240 88 236 Q129 230 154 246 " +
      "Q181 263 207 262 Q232 264 255 256 Q280 249 299 261 " +
      "Q318 268 336 254 Q355 243 377 251 Q355 255 344 267 " +
      "Q321 284 295 275 Q278 267 255 275 Q231 283 206 279 " +
      "Q184 280 159 267 Q141 256 120 260 Q94 266 74 254 " +
      "Q49 240 28 237 Q14 235 6 233Z",
  );
  canvas.drawShape(
    0xc9f1fbf4,
    "M23 254 Q35 250 43 254 Q49 258 59 256 Q52 260 43 258 Q34 254 23 254Z " +
      "M82 246 Q94 247 101 244 Q114 239 125 243 Q113 242 105 247 Q96 250 82 246Z " +
      "M149 253 Q158 253 166 258 Q172 263 184 263 Q173 266 164 261 Q158 256 149 253Z " +
      "M250 267 Q268 260 279 260 Q288 261 294 264 Q278 261 266 265 Q257 269 250 267Z " +
      "M347 183 Q357 184 362 179 Q366 176 372 177 Q366 179 364 182 Q356 187 347 183Z " +
      "M285 404 Q295 404 301 398 Q306 394 313 396 Q307 396 303 401 Q296 407 285 404Z",
  );
}

/** Stone paving, brick quays and the open squares between the buildings. */
export function paintVeniceLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffebd0ac,
    "M151 47 Q174 13 203 14 Q235 12 257 37 Q266 51 271 67 " +
      "Q277 80 296 91 Q306 102 302 121 Q298 142 314 154 " +
      "Q328 169 324 190 Q324 203 331 218 Q327 237 304 240 " +
      "Q281 240 265 237 Q245 239 226 244 Q198 249 176 237 " +
      "Q142 216 117 218 Q95 220 69 224 L59 215 " +
      "Q80 210 102 211 Q140 212 140 190 Q137 170 110 162 " +
      "Q85 158 66 144 Q63 134 81 120 Q95 110 103 95 Q111 77 131 68Z " +
      "M51 279 Q50 266 65 264 Q81 264 96 273 Q109 280 128 276 " +
      "Q145 272 158 283 Q183 299 211 296 Q232 298 255 292 " +
      "Q276 286 291 292 Q313 303 334 296 Q343 302 331 315 " +
      "Q311 325 300 347 Q294 362 272 369 Q256 377 243 396 " +
      "Q233 413 211 419 Q189 421 173 433 Q154 416 126 415 " +
      "Q110 415 103 401 Q96 391 75 382 Q61 375 65 360 " +
      "Q69 349 58 334 Q53 325 57 311 Q64 296 51 279Z",
  );
  canvas.drawShape(
    0xffc88d79,
    "M49 207 Q55 199 75 202 Q91 204 111 202 Q127 199 126 190 " +
      "Q135 203 122 210 Q106 215 81 211 Q60 211 51 218Z " +
      "M57 222 Q69 228 89 225 L122 222 Q147 222 170 237 " +
      "Q188 248 211 248 Q230 250 253 243 Q278 239 291 246 " +
      "Q311 254 333 242 Q328 252 317 254 Q295 261 282 253 " +
      "Q270 247 254 250 Q230 256 210 255 Q183 254 164 243 " +
      "Q140 228 120 229 L85 232 Q65 235 57 222Z " +
      "M38 275 Q37 258 59 254 Q76 251 93 261 Q105 268 124 265 " +
      "Q144 261 166 274 Q187 285 210 284 Q237 286 256 280 " +
      "Q279 271 296 280 Q311 288 328 285 Q344 283 349 298 " +
      "Q338 287 325 290 Q308 294 290 287 Q275 281 256 287 " +
      "Q234 294 209 291 Q187 293 162 280 Q141 268 126 272 " +
      "Q103 277 88 267 Q57 249 38 275Z",
  );
  canvas.drawShape(
    0xfff7e5c4,
    "M113 111 L151 101 L177 114 L154 145 L120 144Z " +
      "M195 164 Q213 146 233 163 L226 191 L203 200 L181 184Z " +
      "M274 184 L319 168 L324 198 L313 221 L271 222Z " +
      "M62 298 L92 284 L119 294 L105 317 L64 324Z " +
      "M150 307 L195 315 L180 346 L155 350 L131 335Z " +
      "M226 345 L280 337 L291 354 L261 380 L230 379Z " +
      "M124 382 L154 372 L174 392 L167 416 L128 410Z",
  );
  canvas.drawShape(
    0xffd8b896,
    "M119 126 L163 112 L166 114 L121 129Z M129 136 L158 126 L158 129 L130 139Z " +
      "M189 178 L217 166 L219 168 L190 181Z M200 188 L225 177 L225 180 L201 191Z " +
      "M285 209 L318 197 L318 200 L284 213Z M292 216 L317 207 L316 210 L292 219Z " +
      "M146 328 L175 320 L179 322 L145 331Z M148 337 L168 331 L168 334 L149 340Z " +
      "M232 361 L274 349 L275 352 L232 364Z M242 370 L267 362 L265 366 L241 373Z " +
      "M133 400 L158 388 L160 390 L134 403Z",
  );
}

/** Rows of narrow houses with tiled roofs and arched canal-facing windows. */
export function paintVeniceHouses(canvas: ArtCanvas): void {
  const rose = 0xffd99883;
  const apricot = 0xffe4b278;
  const ivory = 0xfff4dcad;
  const sage = 0xffbfc39c;
  const clay = 0xffad6759;
  const plum = 0xff946164;
  for (const [x, y, scale, wall, roof] of [
    [106.0, 114.0, 0.91, ivory, clay],
    [127.0, 108.0, 0.83, apricot, plum],
    [90.0, 134.0, 1.03, rose, clay],
    [112.0, 140.0, 0.85, sage, plum],
    [132.0, 139.0, 0.91, ivory, clay],
    [239.0, 79.0, 0.83, apricot, plum],
    [258.0, 90.0, 0.78, rose, clay],
    [308.0, 183.0, 0.95, ivory, clay],
    [327.0, 185.0, 0.84, rose, plum],
    [65.0, 307.0, 0.74, apricot, clay],
    [79.0, 298.0, 0.83, ivory, plum],
    [76.0, 367.0, 0.91, rose, plum],
    [95.0, 371.0, 0.74, ivory, clay],
    [279.0, 327.0, 0.99, rose, clay],
    [305.0, 318.0, 1.0, apricot, plum],
    [275.0, 352.0, 0.86, ivory, clay],
    [296.0, 342.0, 0.83, sage, plum],
    [226.0, 397.0, 0.76, rose, plum],
    [244.0, 390.0, 0.75, apricot, clay],
  ]) {
    house(canvas, x, y, scale, wall, roof);
  }
}

function house(canvas: ArtCanvas, x: number, y: number, scale: number, wall: Color, roof: Color): void {
  canvas.save();
  canvas.translate(x, y);
  canvas.scale(scale);
  canvas.drawShape(0x26926e57, "M-12 -1 L5 -6 L18 -4 L21 -1 L8 5 L-12 2Z");
  canvas.drawShape(wall, "M-10 -28 L4 -31 L13 -25 L13 -6 L5 0 L-10 -3Z");
  canvas.drawShape(0x23904b47, "M5 -25 L13 -25 L13 -6 L5 0Z");
  canvas.drawShape(roof, "M-13 -26 L-6 -38 L5 -39 L15 -28 L6 -22Z");
  canvas.drawShape(0x4bf8c69b, "M-13 -26 L-6 -38 L5 -39 L6 -36 L-5 -34 L-9 -25Z");
  canvas.drawShape(
    0xff765b62,
    "M-6 -17 L-6 -20 Q-4 -24 -2 -20 L-2 -16Z " + "M0 -16 L0 -19 Q2 -22 3 -18 L3 -15Z M-3 -3 L-3 -10 Q-1 -14 2 -9 L2 -2Z",
  );
  canvas.drawShape(0xadfdeac8, "M-8 -14 L4 -12 L4 -11 L-8 -13Z");
  canvas.restore();
}

/** Pale stone stairs and one arched span across the Grand Canal. */
export function paintVeniceBridge(canvas: ArtCanvas, deck: Rect): void {
  canvas.save();
  canvas.translate(deck.left, deck.top);
  canvas.scale(rect.width(deck) / 26, rect.height(deck) / 47);
  canvas.drawShape(0x38556b79, "M2 0 L28 0 L36 10 L36 43 L28 49 L2 48Z");
  canvas.drawShape(0xffac8c85, "M24 1 L34 7 L34 14 Q32 12 31 19 Q26 39 34 38 " + "L34 45 L24 49Z");
  canvas.drawShape(0xfff3dfb7, "M0 0 L24 0 Q26 9 27 20 Q28 36 26 46 L0 47Z");
  canvas.drawShape(
    0xffccb198,
    "M2 5 L24 5 L24 7 L2 7Z M2 12 L25 11 L25 13 L2 14Z " +
      "M2 18 L25 17 L25 19 L2 20Z M2 29 L25 28 L25 30 L2 31Z " +
      "M2 35 L25 34 L25 36 L2 37Z M2 41 L24 40 L24 42 L2 43Z",
  );
  canvas.drawShape(
    0xffffedcb,
    "M-2 0 L2 0 L2 47 L-2 48Z M21 0 L25 0 Q29 13 29 24 " + "Q29 36 27 47 L23 47 Q25 35 25 24 Q25 12 21 0Z",
  );
  canvas.restore();
}

/** A gondola and striped mooring posts, shared by the map and stamp. */
export function paintVeniceCanal(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffa3cdd8,
    "M1 35 Q14 26 37 28 Q61 23 81 35 Q95 42 103 49 " + "Q101 60 85 62 Q63 69 34 64 Q12 66 2 55Z",
  );
  canvas.drawShape(0xffbadfe1, "M3 54 Q26 60 45 55 Q69 51 92 56 Q77 66 46 66 Q20 67 3 58Z");
  canvas.drawShape(0xffb47d68, "M81 40 Q87 34 95 36 L105 40 L108 46 L91 51 L83 47Z");
  canvas.drawShape(0xffe8c493, "M81 41 L94 36 L104 40 L90 45Z M85 47 L103 41 L105 43 L89 49Z");
  pole(canvas, 90, 44);
  pole(canvas, 103, 48);
  canvas.drawShape(
    0xd7f0fbf1,
    "M9 53 Q22 56 35 53 Q45 50 51 52 Q42 53 35 56 Q18 59 9 53Z " + "M36 60 Q59 64 81 55 Q68 66 45 63Z",
  );
  canvas.drawShape(
    0xff394454,
    "M10 38 Q18 45 30 48 Q51 51 66 43 Q78 38 81 29 " + "L86 28 Q84 38 78 44 Q68 53 51 56 Q25 61 15 49Z",
  );
  canvas.drawShape(0xff5d5a60, "M14 41 Q35 55 63 45 Q74 41 81 32 Q79 41 66 47 " + "Q39 58 19 47Z");
  canvas.drawShape(0xffb3675b, "M37 48 L40 40 L53 39 L59 44 L54 47Z M36 48 L55 46 L53 50 L38 52Z");
  canvas.drawShape(0xfff8dcac, "M83 28 L84 24 L89 23 L88 26 L86 26 L86 28Z M24 49 Q37 53 51 50 L50 52 Q33 56 24 51Z");
}

function pole(canvas: ArtCanvas, x: number, y: number): void {
  canvas.save();
  canvas.translate(x, y);
  canvas.drawShape(0xfff1d9b5, "M-1 0 L-1 -21 Q1 -24 4 -22 L5 -1Z");
  canvas.drawShape(
    0xffb45f5a,
    "M0 -21 L4 -22 L4 -18 L0 -16Z " + "M0 -13 L4 -15 L4 -11 L0 -9Z M0 -6 L4 -8 L5 -4 L0 -2Z",
  );
  canvas.restore();
}

/** How Mobile's map paints Venice (`island_landmark.dart`). */
export const veniceScenery: IslandScenery = {
  shallows: paintVeniceLagoon,
  ground: paintVeniceLand,
  bank: paintVeniceHouses,
  landmark: (canvas) => paintVeniceCanal(canvas),
  footbridge: paintVeniceBridge,
};
