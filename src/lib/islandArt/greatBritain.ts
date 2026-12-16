/**
 * Great Britain's scenery, from Ella Mobile's `great_britain_scenery.dart`,
 * shape for shape. Map points, as its shoreline.
 */

import type { ArtPath } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

export function paintBritainShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [23.0, 0xffb1d2df],
    [11.0, 0xffc4e1e4],
    [4.0, 0xffd8e9e9],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xccf7fdff,
    "M60 47 Q71 49 77 44 Q82 41 87 43 Q80 44 78 47 Q70 52 60 47Z " +
      "M84 117 Q90 112 102 112 Q108 110 111 106 Q112 112 105 114 Q96 114 84 117Z " +
      "M316 160 Q324 163 332 157 Q338 156 342 158 Q336 158 333 161 Q325 166 316 160Z " +
      "M25 310 Q32 313 38 310 Q42 308 47 310 Q38 311 36 314 Q30 316 25 310Z " +
      "M311 365 Q320 367 326 361 Q332 358 338 360 Q330 361 328 364 Q320 370 311 365Z " +
      "M224 441 Q231 441 237 436 Q244 431 250 433 Q242 434 240 438 Q231 445 224 441Z",
  );
}

/** Heather on the northern hills, and hedged fields in the south. */
export function paintBritainLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffc2d096,
    "M186 17 Q216 10 235 31 Q237 39 219 44 Q206 48 212 62 " +
      "Q223 82 249 74 Q269 67 271 90 Q269 108 273 120 " +
      "Q281 134 284 143 Q282 164 293 175 Q308 189 304 208 " +
      "Q303 222 315 239 Q324 253 312 269 Q307 286 319 299 " +
      "Q329 311 309 325 Q288 336 287 351 Q293 373 274 382 " +
      "Q254 390 240 390 Q224 395 210 414 Q191 412 176 422 " +
      "Q165 429 150 421 Q136 415 121 419 Q107 420 96 413 " +
      "Q83 413 71 421 Q59 435 48 430 Q63 420 74 409 " +
      "Q91 392 89 374 Q83 359 87 348 Q100 326 86 307 " +
      "Q73 296 56 295 Q50 285 66 269 Q82 255 78 238 " +
      "Q70 224 80 208 Q91 195 105 187 Q114 179 111 164 " +
      "Q100 149 107 138 Q113 133 128 136 Q149 136 149 115 " +
      "Q151 101 133 92 Q125 86 134 77 Q154 69 156 52 Q161 24 186 17Z",
  );
  canvas.drawShape(
    0xff9daba5,
    "M155 59 L173 36 Q179 28 185 35 L202 54 L216 48 L233 69 " +
      "Q220 83 204 79 Q190 74 177 81 Q164 86 144 83 Z " +
      "M132 115 L145 96 L162 87 Q168 83 174 93 L186 104 L199 101 " +
      "L215 115 Q196 122 179 114 Q169 111 158 120 Q145 126 132 115Z",
  );
  canvas.drawShape(
    0xffb1adb6,
    "M146 80 L173 36 Q179 28 185 35 L199 51 Q186 47 182 49 " +
      "L175 64 L165 62 L161 76Z M158 94 L166 88 Q172 87 175 94 " +
      "L187 106 Q177 101 169 105 L158 114 L145 118Z",
  );
  canvas.drawShape(
    0xffe1d5c5,
    "M165 50 L173 36 Q179 29 185 35 L192 43 L182 40 L174 46Z " +
      "M158 95 L166 89 Q170 86 174 92 L179 99 L168 95 L163 99Z",
  );
  canvas.drawShape(
    0xffb0c284,
    "M272 154 Q299 165 304 192 Q306 207 302 223 " +
      "Q285 212 275 197 Q264 182 272 154Z " +
      "M86 250 Q106 239 138 243 Q161 245 172 231 Q194 238 182 252 " +
      "Q164 268 145 263 Q117 259 90 280 Q77 281 79 267Z " +
      "M145 353 Q174 344 192 320 Q209 297 241 297 Q221 311 214 327 " +
      "Q201 350 181 356 Q169 360 162 369Z",
  );
  canvas.drawShape(
    0xffd8d392,
    "M267 227 L296 214 L305 232 L277 245Z " +
      "M278 249 L310 235 L318 252 L287 267Z " +
      "M251 239 L267 232 L275 250 L258 259Z " +
      "M262 265 L279 257 L285 274 L271 283Z " +
      "M57 278 L77 267 L92 278 L72 294Z " +
      "M86 292 L105 281 L121 293 L102 305Z " +
      "M89 355 L107 344 L123 352 L102 366Z " +
      "M111 369 L129 357 L146 365 L128 380Z " +
      "M130 383 L148 373 L158 386 L142 396Z",
  );
  canvas.drawShape(
    0xff98b179,
    "M263 235 L295 218 L297 221 L263 239Z M274 257 L310 239 L312 242 L274 261Z " +
      "M255 255 L268 247 L270 250 L256 258Z M266 279 L284 270 L285 273 L267 282Z " +
      "M64 284 L82 273 L85 276 L67 288Z M104 367 L127 353 L130 356 L107 370Z " +
      "M123 385 L142 373 L145 377 L127 388Z",
  );
}

/** The exposed chalk bends above the sea at the far end of the trail. */
export function paintBritainCliffs(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffadad97,
    "M238 396 Q252 366 273 354 Q286 340 299 334 " +
      "L304 342 Q299 347 301 358 Q305 372 291 383 " +
      "Q274 398 254 400 L239 406Z",
  );
  canvas.drawShape(
    0xfff4ead0,
    "M242 397 Q251 374 270 362 Q283 348 298 342 " +
      "Q295 351 299 359 Q300 372 288 380 " +
      "Q274 394 251 398 L240 404Z",
  );
  canvas.drawShape(
    0xffc8bdac,
    "M249 392 L253 379 L260 376 L258 386 L266 383 L263 393Z " +
      "M272 380 L279 363 L282 359 L281 370 L286 368 L284 381Z " +
      "M289 372 L291 358 L295 354 L295 363Z",
  );
  canvas.drawShape(
    0xffa4b887,
    "M240 393 Q248 373 265 360 Q281 342 298 337 " + "L299 342 Q280 353 270 367 Q252 378 240 393Z",
  );
}

export function paintBritainTrees(canvas: ArtCanvas): void {
  for (const [x, y, scale] of [
    [232.0, 105.0, 0.62],
    [287.0, 153.0, 0.61],
    [306.0, 198.0, 0.63],
    [84.0, 258.0, 0.67],
    [263.0, 314.0, 0.75],
    [279.0, 318.0, 0.57],
    [92.0, 386.0, 0.69],
    [111.0, 396.0, 0.62],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    canvas.drawShape(0x37778b69, "M-11 0 Q0 -6 11 -1 Q21 0 15 5 Q0 8 -11 0Z");
    canvas.drawShape(0xff856f58, "M-2 2 L-2 -15 L2 -15 L2 2Z");
    canvas.drawShape(
      0xff738f6f,
      "M-12 -8 Q-16 -16 -9 -19 Q-11 -27 -3 -29 Q3 -37 9 -28 " +
        "Q16 -28 14 -21 Q21 -17 17 -11 Q12 -7 5 -9 Q-3 -5 -12 -8Z",
    );
    canvas.drawShape(
      0xffa6b887,
      "M-11 -16 Q-9 -20 -6 -20 Q-7 -25 0 -27 " + "Q3 -31 7 -28 Q1 -25 0 -20 Q-5 -21 -7 -15Z",
    );
    canvas.restore();
  }
}

/** Westminster's clock tower and a London double-decker on the map and stamp. */
export function paintBritainLandmark(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xff95b3af,
    "M2 68 Q21 59 41 64 Q64 65 81 62 Q101 62 103 73 " + "Q101 78 89 79 Q64 87 42 82 Q21 85 6 79Z",
  );
  canvas.drawShape(
    0xffe8d3a0,
    "M8 69 L8 58 L14 53 L27 53 L27 61 L36 60 L43 54 L58 53 " +
      "L67 58 L67 65 L99 66 L101 74 Q75 79 53 74 Q30 78 8 73Z",
  );
  canvas.drawShape(
    0xffb89a77,
    "M9 58 L14 53 L28 53 L28 56 L15 56 L10 61Z " +
      "M37 60 L44 54 L58 53 L67 58 L64 60 L57 56 L45 57 L39 63Z " +
      "M15 65 L15 59 L18 59 L18 65Z M21 66 L21 59 L23 59 L23 65Z " +
      "M45 67 L45 60 L48 60 L48 67Z M51 66 L51 60 L54 60 L54 66Z",
  );
  canvas.drawShape(
    0xffb39468,
    "M25 68 L25 35 L22 35 L22 30 L29 30 L29 19 L34 12 L36 4 " +
      "L39 13 L46 20 L46 29 L48 31 L48 36 L44 36 L44 68Z",
  );
  canvas.drawShape(
    0xfff2d59a,
    "M25 68 L25 36 L39 36 L39 69Z " + "M24 30 L26 27 L26 21 L34 13 L36 4 L37 15 L41 21 L41 29 " + "L43 33 L23 33Z",
  );
  canvas.drawShape(
    0xff64746d,
    "M24 22 L31 16 L36 4 L39 13 L46 20 L45 23 L40 19 L36 13 " +
      "L33 19 L28 23Z M29 69 L29 54 L31 50 L33 54 L33 69Z " +
      "M35 61 L35 51 L37 51 L37 62Z M27 31 L27 24 L29 24 L29 31Z " +
      "M32 30 L32 22 L34 22 L34 30Z M37 30 L37 23 L39 24 L39 31Z",
  );
  canvas.drawCircle([32, 41], 7, { color: 0xff7b6b54 });
  canvas.drawCircle([32, 41], 5.4, { color: 0xfff9ecc4 });
  canvas.drawShape(0xff554d4f, "M31 37 L33 37 L33 40 L36 42 L35 43 L31 42Z");
  canvas.drawShape(
    0xff9f4547,
    "M51 52 Q51 48 56 47 L86 45 Q93 45 97 52 L99 65 L94 71 " + "L50 75 L46 72 L46 56Z",
  );
  canvas.drawShape(0xffcc6152, "M50 52 L87 49 L90 53 L91 69 L49 73 L47 70 L47 56Z");
  canvas.drawShape(
    0xfff4d5ac,
    "M51 55 L87 52 L88 58 L51 61Z M52 65 L86 62 L87 67 L52 70Z " + "M91 53 L95 55 L96 60 L92 60Z",
  );
  canvas.drawShape(
    0xffaa5047,
    "M58 55 L60 54 L60 60 L58 60Z M67 54 L69 53 L69 60 L67 60Z " +
      "M77 53 L79 53 L79 59 L77 59Z M61 64 L63 64 L63 70 L61 70Z " +
      "M72 63 L74 63 L74 69 L72 69Z M81 63 L83 62 L83 68 L81 68Z",
  );
  canvas.drawCircle([57, 74], 4.6, { color: 0xff504a53 });
  canvas.drawCircle([84, 71], 4.6, { color: 0xff504a53 });
  canvas.drawCircle([57, 74], 1.7, { color: 0xffc7b2a6 });
  canvas.drawCircle([84, 71], 1.7, { color: 0xffc7b2a6 });
}

export const greatBritainScenery: IslandScenery = {
  shallows: paintBritainShallows,
  ground: paintBritainLand,
  bank: (canvas) => {
    paintBritainCliffs(canvas);
    paintBritainTrees(canvas);
  },
  landmark: (canvas) => paintBritainLandmark(canvas),
};
