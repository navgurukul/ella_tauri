/**
 * The Maldives' scenery, from Ella Mobile's `maldives_scenery.dart`, shape
 * for shape. Map points, as its shoreline.
 */

import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

/** Draws the shallow reef shelf and the deeper lagoon in map coordinates. */
export function paintMaldivesReef(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffa6d9dd,
    "M47 62 C67 40 108 35 149 38 Q173 4 208 1 Q253 -2 287 37 " +
      "Q316 70 324 98 Q349 119 351 172 Q347 206 363 235 " +
      "Q383 285 358 323 Q345 340 357 367 Q372 395 344 417 " +
      "Q319 432 288 427 Q263 454 219 457 Q159 465 119 430 " +
      "Q95 409 84 384 Q48 375 30 348 Q12 321 28 290 " +
      "Q39 269 35 246 Q14 219 26 179 Q35 154 29 127 Q24 91 47 62Z",
  );
  canvas.drawShape(
    0xffa2e4d5,
    "M58 69 Q84 47 145 51 Q173 13 206 11 Q252 8 278 43 " +
      "Q300 73 309 103 Q336 124 339 166 Q337 210 353 244 " +
      "Q367 275 352 304 Q330 339 345 374 Q355 396 334 408 " +
      "Q313 421 279 416 Q260 440 220 445 Q160 455 125 417 " +
      "Q102 398 94 375 Q62 366 43 343 Q25 325 41 295 " +
      "Q56 268 48 246 Q29 225 37 186 Q47 158 41 127 Q35 92 58 69Z",
  );
  canvas.drawShape(
    0xff7dccca,
    "M71 105 Q98 76 134 83 Q157 86 176 109 Q192 127 218 131 " +
      "Q243 144 232 178 Q218 208 232 223 Q244 239 279 235 " +
      "Q305 232 314 246 Q323 261 305 278 Q281 296 263 280 " +
      "Q237 251 210 275 Q193 296 158 284 Q133 275 110 297 " +
      "Q88 319 67 308 Q53 298 66 275 Q83 246 66 224 " +
      "Q46 198 56 173 Q66 150 60 132 Q56 120 71 105Z",
  );
  canvas.drawShape(
    0xff68b9be,
    "M86 119 Q115 96 144 107 Q155 111 166 127 Q180 143 202 148 " +
      "Q220 151 214 172 Q204 195 211 214 Q219 235 206 250 " +
      "Q190 271 166 263 Q138 251 115 270 Q90 286 81 269 " +
      "Q72 256 85 235 Q95 216 82 200 Q67 179 76 159 Q84 145 80 133 " +
      "Q78 125 86 119Z",
  );
  // Quiet sand tracks along the reef edge and broken foam at its openings.
  canvas.drawShape(
    0xffcef2e3,
    "M45 105 Q55 84 75 77 Q61 77 52 87 Q46 94 45 105Z " +
      "M105 66 Q119 64 130 68 Q124 62 112 63 Q104 63 100 68Z " +
      "M294 92 Q306 102 311 118 Q313 106 305 98 Q298 94 294 92Z " +
      "M348 272 Q354 283 350 297 Q358 291 355 280 Q353 275 348 272Z " +
      "M52 328 Q58 343 77 349 Q65 348 58 342 Q51 335 52 328Z " +
      "M302 410 Q322 410 334 400 Q332 409 317 412 Q309 414 302 410Z " +
      "M148 429 Q161 437 177 438 Q166 442 154 435Z",
  );
  canvas.drawShape(
    0xadffffff,
    "M18 156 Q26 158 31 154 Q38 152 44 155 Q37 156 32 159 Q25 162 18 157Z " +
      "M333 80 Q342 81 348 78 Q355 76 361 80 Q353 79 347 82 Q341 85 333 81Z " +
      "M353 192 Q362 196 369 191 Q375 188 383 192 Q374 192 370 195 Q361 200 353 193Z " +
      "M7 250 Q15 250 19 247 Q25 245 29 249 Q24 248 20 251 Q14 254 7 251Z " +
      "M29 374 Q39 376 44 372 Q50 370 54 373 Q48 373 45 376 Q38 379 29 375Z " +
      "M337 438 Q345 440 350 436 Q356 434 362 437 Q355 437 350 440 Q344 442 337 439Z",
  );

  // Coral heads and seagrass show through the water at the quieter edges.
  for (const [x, y, scale] of [
    [103.0, 120.0, 0.72],
    [183.0, 119.0, 0.7],
    [78.0, 237.0, 0.82],
    [117.0, 259.0, 0.68],
    [299.0, 261.0, 0.86],
    [302.0, 329.0, 0.63],
    [96.0, 388.0, 0.65],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    canvas.drawShape(0x7067afa7, "M-16 4 Q-18 -3 -4 -5 Q11 -5 15 2 Q17 9 2 10 Q-12 10 -16 4Z");
    canvas.drawShape(
      0xffe4a6a7,
      "M-3 4 Q-4 -2 -9 -5 Q-11 -7 -9 -10 " +
        "Q-6 -11 -4 -7 L-2 -4 Q-2 -9 0 -13 Q3 -16 5 -13 Q5 -11 3 -8 " +
        "L2 -4 Q5 -8 9 -8 Q13 -8 12 -5 Q11 -4 8 -4 Q4 -2 3 4 Q0 6 -3 4Z",
    );
    canvas.drawShape(0xff96c9ab, "M8 7 Q9 0 15 -1 Q15 4 12 7Z " + "M-11 6 Q-17 3 -17 -2 Q-12 -2 -9 5Z");
    canvas.restore();
  }
}

/** Pale beach and low bands of vegetation inside the island outlines. */
export function paintMaldivesLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xfff4dca2,
    "M134 82 Q156 110 185 109 Q216 108 221 143 Q232 171 227 187 " +
      "Q221 220 251 231 L222 243 L191 165 L128 108Z " +
      "M120 345 Q143 377 140 401 Q149 431 190 446 L145 451 L110 416 L99 355Z " +
      "M260 267 Q280 278 279 306 Q269 341 264 363 Q273 385 258 411 " +
      "Q245 432 214 438 L260 443 L296 404 L297 266Z",
  );
  canvas.drawShape(
    0xffcedda4,
    "M153 67 Q154 47 175 33 Q191 23 210 27 Q231 29 242 43 " +
      "Q252 56 247 74 Q247 87 267 104 Q285 121 293 151 " +
      "Q306 184 285 200 Q269 212 251 205 Q235 202 233 184 " +
      "Q234 154 222 134 Q211 111 183 103 Q160 98 153 88 Q148 79 153 67Z " +
      "M123 310 Q144 291 169 300 Q194 312 217 296 Q242 278 257 282 " +
      "Q279 286 268 315 Q256 340 258 366 Q269 397 244 414 " +
      "Q218 434 186 430 Q154 427 143 403 Q140 382 126 361 Q111 341 123 310Z",
  );
  canvas.drawShape(
    0xffafcd9b,
    "M160 74 Q169 58 185 58 Q156 77 180 94 Q161 90 160 74Z " +
      "M285 133 Q304 175 286 195 Q274 205 260 202 Q280 196 285 182 " +
      "Q293 159 285 133Z " +
      "M241 292 Q257 281 265 288 Q273 302 261 321 Q251 342 251 356 " +
      "Q242 345 250 324 Q261 301 241 292Z " +
      "M145 393 Q161 405 174 410 Q185 419 203 421 Q173 429 151 412Z",
  );
}

export function paintMaldivesPalms(canvas: ArtCanvas): void {
  for (const [x, y, scale] of [
    [163.0, 75.0, 0.68],
    [175.0, 92.0, 0.45],
    [290.0, 191.0, 0.57],
    [274.0, 311.0, 0.72],
    [257.0, 329.0, 0.49],
    [155.0, 391.0, 0.65],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    canvas.drawShape(0x47698663, "M-7 3 Q-6 -1 5 -2 Q16 -5 21 0 Q19 4 5 6 Q-5 7 -7 3Z");
    canvas.drawShape(0xffab825f, "M-3 3 Q-6 -12 1 -28 L4 -28 Q1 -14 3 2Z");
    canvas.drawShape(
      0xff477c6b,
      "M1 -28 Q-9 -41 -24 -32 Q-23 -40 -13 -42 " +
        "Q-11 -50 -18 -50 Q-4 -53 2 -36 Q6 -50 19 -47 Q11 -44 8 -36 " +
        "Q21 -42 30 -31 Q17 -35 8 -30 Q24 -29 25 -18 Q13 -26 5 -26 " +
        "Q-3 -25 -11 -17 Q-13 -28 1 -30Z",
    );
    canvas.drawShape(
      0xff83b28a,
      "M-22 -33 Q-13 -42 0 -32 Q-10 -36 -22 -33Z " +
        "M1 -37 Q-3 -47 -13 -49 Q-5 -47 1 -37Z M6 -35 Q15 -40 25 -35 " +
        "Q16 -37 6 -33Z M8 -29 Q19 -28 23 -21 Q14 -26 8 -29Z",
    );
    canvas.restore();
  }
}

/** A manta gliding over coral, in the 112 × 78 landmark box. Reused in the
 * island list and the earned stamp. */
export function paintMaldivesManta(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xa59be3d2,
    "M2 43 Q9 14 43 9 Q62 7 95 19 Q112 27 111 43 " + "Q110 58 89 65 Q73 72 44 70 Q17 69 4 56 Q0 51 2 43Z",
  );
  canvas.drawShape(
    0x8acaf4e0,
    "M8 46 Q14 29 27 25 Q21 32 20 40 Q14 49 9 54Z " + "M19 56 Q34 63 48 60 Q37 67 27 63Z M87 21 Q101 26 107 34 Q105 24 94 22Z",
  );
  canvas.drawShape(
    0xa85b9d9f,
    "M13 42 Q27 38 48 25 Q59 18 65 26 Q74 26 80 17 " +
      "Q80 32 75 42 Q72 49 63 52 Q56 58 49 64 Q43 69 36 69 " +
      "Q49 63 52 55 Q42 50 32 50 Q18 48 13 42Z",
  );
  canvas.drawShape(
    0xff36677c,
    "M9 35 Q27 34 44 22 Q55 14 63 20 " +
      "Q71 20 78 10 Q81 9 80 13 Q80 26 76 34 Q71 42 63 44 " +
      "Q53 49 45 47 Q35 44 27 44 Q16 44 9 38 Q7 36 9 35Z " +
      "M58 43 Q54 51 49 56 Q44 62 37 64 Q35 63 37 62 Q42 60 47 53 " +
      "Q51 47 52 43Z",
  );
  canvas.drawShape(
    0xff88bac0,
    "M13 35 Q29 33 45 22 Q54 15 59 19 " + "Q51 20 46 25 Q32 36 13 37Z M64 23 Q73 19 79 12 Q77 24 72 28 " + "Q68 29 64 23Z",
  );
  canvas.drawShape(
    0xffe4eac8,
    "M53 22 Q56 16 61 16 Q64 16 64 19 " + "Q61 18 58 23Z M64 22 Q69 18 71 14 Q73 12 74 14 Q74 17 70 21Z",
  );
  canvas.drawShape(0xff183f52, "M57 24 Q60 22 61 24 Q60 27 57 26Z M69 25 Q71 23 73 24 Q72 27 70 27Z");
  canvas.drawShape(
    0xfff0ad9f,
    "M81 61 Q79 55 74 51 Q71 48 73 45 Q76 43 79 47 " +
      "L82 51 Q81 43 84 40 Q87 38 89 42 L87 52 Q90 46 95 46 " +
      "Q99 47 96 50 Q90 53 89 60 Q87 64 81 61Z",
  );
  canvas.drawShape(
    0xffffe8b6,
    "M91 36 Q97 30 104 35 L109 32 L108 40 L104 37 " + "Q97 42 91 36Z M92 59 Q97 54 102 58 L106 55 L106 62 L102 60 Q96 63 92 59Z",
  );
}

/** How Mobile's map paints the Maldives (`island_landmark.dart`). The
 * footbridge is the shared plank bridge. */
export const maldivesScenery: IslandScenery = {
  shallows: (canvas) => paintMaldivesReef(canvas),
  ground: paintMaldivesLand,
  bank: paintMaldivesPalms,
  landmark: (canvas) => paintMaldivesManta(canvas),
};
