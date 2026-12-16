/**
 * Madagascar's scenery, from Ella Mobile's `madagascar_scenery.dart`, shape
 * for shape. Map points, as its shoreline.
 */

import type { ArtCanvas } from "./canvas";
import type { ArtPath } from "./path";
import type { IslandScenery } from "./scenery";

/** Turquoise shallows broken by the bays and the islands off the north coast. */
export function paintMadagascarShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [29.0, 0xffaad6d5],
    [15.0, 0xffbde4d8],
    [5.0, 0xffd9f0e0],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xcfffffff,
    "M271 30 Q278 27 283 29 Q286 30 292 29 Q287 32 282 31 Q276 30 271 30Z " +
      "M114 109 Q123 108 128 102 Q134 97 143 98 Q134 100 130 105 Q124 111 114 109Z " +
      "M314 111 Q322 115 327 112 Q334 110 339 112 Q333 112 328 115 Q322 118 314 111Z " +
      "M19 274 Q27 277 33 272 Q38 269 43 271 Q36 272 33 276 Q26 280 19 274Z " +
      "M286 339 Q295 337 299 331 Q303 328 310 329 Q303 330 300 334 Q295 341 286 339Z " +
      "M78 420 Q85 424 91 421 Q97 419 101 423 Q95 422 91 425 Q86 427 78 420Z " +
      "M216 442 Q227 441 230 435 Q233 432 240 433 Q234 434 231 439 Q225 445 216 442Z",
  );
}

/** Rust-red earth to the west, with folds of greener highland to the east. */
export function paintMadagascarLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffe9bb88,
    "M248 18 Q251 43 265 62 Q275 84 274 101 Q288 114 288 135 " +
      "Q285 149 296 174 Q301 201 288 233 Q277 256 277 284 " +
      "Q278 303 265 324 Q253 347 252 365 Q249 390 231 410 " +
      "Q216 426 178 427 Q155 423 137 419 Q122 411 105 401 " +
      "Q82 389 80 368 Q77 344 67 332 Q54 320 58 302 " +
      "Q61 287 67 272 Q72 259 67 235 Q63 214 80 201 " +
      "Q98 186 93 168 Q87 152 106 148 Q130 149 140 127 " +
      "Q149 104 168 97 Q184 90 190 70 Q195 57 211 52 Q231 44 248 18Z",
  );
  canvas.drawShape(
    0xffdea277,
    "M82 211 Q93 198 109 196 Q132 193 147 178 " +
      "Q164 162 193 161 Q186 184 158 200 Q148 215 119 222 " +
      "Q92 228 91 248 Q84 267 68 270 Q72 248 67 233 Q68 220 82 211Z " +
      "M71 287 Q96 277 109 257 Q126 239 148 241 " +
      "Q169 244 186 228 Q192 248 161 260 Q131 274 122 289 " +
      "Q104 309 75 315 Q65 317 60 312 Q59 300 71 287Z " +
      "M92 353 Q113 367 137 355 Q164 339 185 342 " +
      "Q183 355 166 367 Q128 392 104 379 Q95 370 92 353Z",
  );
  canvas.drawShape(
    0xfff2cd98,
    "M100 158 Q126 150 138 140 Q151 134 166 135 Q144 142 139 151 " +
      "Q130 160 100 158Z M72 259 Q86 249 98 247 Q111 244 116 237 " +
      "Q107 251 91 254 Q79 258 72 259Z M121 398 Q143 398 157 392 " +
      "Q169 385 180 387 Q167 393 159 399 Q139 408 121 398Z",
  );
  canvas.drawShape(
    0xffb6bf8b,
    "M259 62 Q269 83 270 104 Q287 119 284 137 Q282 150 293 170 " +
      "Q300 192 291 223 Q283 252 282 276 Q280 308 265 327 " +
      "Q255 348 250 365 Q243 390 225 397 Q220 382 228 364 " +
      "Q237 344 235 329 Q231 307 239 291 Q249 273 243 257 " +
      "Q236 237 250 215 Q261 196 255 173 Q248 155 258 138 " +
      "Q265 124 256 103 Q250 86 259 62Z",
  );
  canvas.drawShape(
    0xff9eae82,
    "M268 100 Q281 115 279 136 Q274 152 283 169 " +
      "Q297 197 275 221 Q258 239 259 264 Q249 248 262 222 " +
      "Q274 199 269 179 Q259 157 268 140 Q273 129 265 114Z " +
      "M274 289 Q270 312 259 327 Q247 350 242 360 " +
      "Q245 334 254 319 Q263 303 263 290Z",
  );
  canvas.drawShape(
    0xfff1ce98,
    "M176 105 Q189 99 198 85 Q207 75 223 74 " +
      "Q207 82 203 91 Q195 103 176 105Z " +
      "M187 275 Q203 269 208 256 Q211 276 194 281 Q180 284 174 292 " +
      "Q177 279 187 275Z M117 393 Q105 387 100 376 Q111 385 127 389Z",
  );

  paintTsingy(canvas);

  for (const [x, y, flip] of [
    [202.0, 109.0, 1.0],
    [160.0, 139.0, -1.0],
    [287.0, 200.0, 1.0],
    [78.0, 259.0, -1.0],
    [205.0, 289.0, 1.0],
    [87.0, 349.0, 1.0],
    [152.0, 397.0, -1.0],
    [229.0, 403.0, -1.0],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(flip, 1);
    canvas.drawShape(
      0xff989c6d,
      "M-9 1 Q-8 -3 -4 -2 Q-6 -5 -5 -8 Q-1 -7 0 -2 " + "Q2 -8 6 -8 Q6 -5 3 0 Q7 -3 10 -1 Q7 3 2 3 Q-5 4 -9 1Z",
    );
    canvas.drawShape(0xffb5b27f, "M-6 0 Q-2 0 1 2 L-3 3Z M3 2 L8 -1 L6 2Z");
    canvas.restore();
  }
}

/** The jagged limestone needles and fissures of the Bemaraha plateau. */
function paintTsingy(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffa1a77a,
    "M220 325 Q230 307 248 311 Q266 305 283 313 " + "Q287 327 275 338 Q260 351 242 351 Q224 348 220 325Z",
  );
  canvas.drawShape(
    0xff9a9384,
    "M220 331 L225 319 L230 301 L233 306 L239 293 L242 307 " +
      "L246 298 L251 306 L256 281 L261 286 L264 298 L270 277 " +
      "L276 287 L277 306 L282 294 L286 311 L280 329 " +
      "Q262 342 247 342 Q231 341 220 331Z",
  );
  canvas.drawShape(
    0xffd6c5a8,
    "M221 330 L230 301 L234 311 L230 329 L236 310 L239 293 " +
      "L242 307 L236 330 L246 298 L249 309 L244 333Z " +
      "M247 331 L256 281 L260 289 L257 321 L264 298 L266 307 " +
      "L270 277 L275 285 L271 314 L282 294 L281 312 L272 332 L261 339Z",
  );
  canvas.drawShape(
    0xff776f68,
    "M231 333 L239 312 L235 333 L240 337Z M249 334 L256 298 " +
      "L253 329 L259 321 L257 335Z M266 328 L272 294 L270 320 L276 311 L272 326Z",
  );
  canvas.drawShape(
    0xffb3b984,
    "M218 332 Q221 325 229 329 Q234 328 238 336 " + "Q247 333 251 340 Q237 346 226 340Z M264 341 Q268 333 276 332 " + "Q279 327 284 328 Q282 338 264 341Z",
  );
}

/** The Avenue of the Baobabs, shared by the map and the earned stamp. */
export function paintMadagascarBaobabs(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffd39b71,
    "M2 62 Q13 54 28 55 Q51 49 72 52 Q88 55 95 65 " + "Q92 73 77 74 Q50 80 28 75 Q11 76 2 69Z",
  );
  canvas.drawShape(
    0xffbc7856,
    "M39 74 Q49 66 58 62 Q66 58 67 53 L72 53 Q73 59 66 64 " + "Q58 72 58 77 Q47 78 39 74Z",
  );
  canvas.drawShape(
    0xffefb581,
    "M46 74 Q52 68 62 62 Q55 68 53 76Z M7 66 Q16 62 23 64 " + "Q17 65 13 69Z M71 70 Q79 66 87 68 L84 71Z",
  );
  // The smaller tree sits at the far end of the dirt road.
  baobab(canvas, 59, 57, 0.54, true);
  baobab(canvas, 24, 69, 0.95);
  baobab(canvas, 77, 67, 0.73, true);
}

function baobab(canvas: ArtCanvas, x: number, y: number, scale: number, mirror = false): void {
  canvas.save();
  canvas.translate(x, y);
  canvas.scale(mirror ? -scale : scale, scale);
  canvas.drawShape(0x5489584d, "M-16 1 Q-7 -4 7 -2 Q20 -2 22 2 Q15 8 1 7 Q-14 6 -16 1Z");
  canvas.drawShape(
    0xff8d5748,
    "M-10 3 Q-7 -5 -8 -18 Q-10 -29 -6 -44 " +
      "Q-11 -47 -15 -54 L-11 -56 Q-4 -47 0 -49 " +
      "Q5 -49 9 -58 L13 -56 Q11 -50 7 -44 " +
      "Q10 -32 8 -20 Q7 -6 12 2 Q0 6 -10 3Z",
  );
  canvas.drawShape(
    0xffaf775b,
    "M-7 2 Q-4 -5 -5 -20 Q-7 -31 -3 -45 Q-2 -47 1 -46 " + "Q4 -39 2 -27 Q0 -12 4 3Z",
  );
  canvas.drawShape(0xffc79069, "M-4 -26 Q-5 -35 -2 -43 Q0 -36 -2 -24 L-1 -11 Q-4 -17 -4 -26Z");
  canvas.drawShape(
    0xff7f8d60,
    "M-22 -55 Q-25 -60 -18 -63 Q-15 -70 -6 -68 " +
      "Q2 -75 9 -69 Q18 -70 21 -64 Q28 -64 26 -58 " +
      "Q23 -52 14 -54 Q7 -50 0 -54 Q-8 -50 -13 -54 Q-19 -52 -22 -55Z",
  );
  canvas.drawShape(
    0xffabab71,
    "M-20 -58 Q-17 -63 -12 -63 Q-10 -68 -4 -66 Q2 -72 8 -68 " +
      "Q3 -67 -2 -62 Q-8 -64 -12 -59Z M10 -65 Q17 -68 20 -62 " +
      "Q24 -63 25 -60 Q18 -58 15 -62Z",
  );
  canvas.restore();
}

/** How Mobile's map paints Madagascar (`island_landmark.dart`). Nothing
 * stands on its bank. */
export const madagascarScenery: IslandScenery = {
  shallows: paintMadagascarShallows,
  ground: paintMadagascarLand,
  landmark: (canvas) => paintMadagascarBaobabs(canvas),
};
