/**
 * Iceland's scenery, from Ella Mobile's `iceland_scenery.dart`, shape for
 * shape. Map points, as its shoreline.
 */

import type { ArtPath } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

/** The cold shelf and small white waves round the fjords. */
export function paintIcelandShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [23.0, 0xffa9cbdc],
    [11.0, 0xffb7d9e0],
    [4.0, 0xffd4e9eb],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xcff7fcf3,
    "M23 95 Q32 98 37 94 Q42 91 47 93 Q39 94 36 98 Q28 101 23 95Z " +
      "M50 159 Q59 160 65 156 Q70 153 76 155 Q70 155 66 158 Q59 163 50 159Z " +
      "M308 49 Q319 52 327 47 Q332 45 338 46 Q333 46 329 49 Q320 54 308 49Z " +
      "M349 181 Q357 183 365 178 Q369 175 375 177 Q370 177 367 181 Q358 186 349 181Z " +
      "M15 302 Q23 306 29 301 Q33 297 38 300 Q33 301 30 304 Q22 309 15 302Z " +
      "M259 418 Q266 419 269 415 Q275 411 279 414 Q274 414 272 417 Q266 422 259 418Z",
  );
}

/** Moss-covered lava fields, the ice cap and the coast's dark sand. */
export function paintIcelandLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffbbb6bf,
    "M192 18 Q208 12 227 27 Q240 34 252 27 Q271 20 276 37 " +
      "Q278 47 273 52 Q272 68 294 74 Q310 76 311 86 " +
      "Q315 93 304 104 Q290 120 311 134 Q327 147 313 157 " +
      "Q288 173 309 196 Q322 209 333 213 Q336 221 326 230 " +
      "Q320 244 328 257 Q332 268 319 280 Q307 294 308 307 " +
      "Q310 321 298 326 Q281 338 278 357 Q271 371 255 377 " +
      "Q235 387 227 410 Q216 423 202 423 Q184 426 174 431 " +
      "Q158 437 150 427 Q133 418 111 415 Q94 409 87 396 " +
      "Q78 382 56 374 Q45 363 66 359 Q79 357 83 341 " +
      "Q84 322 70 315 Q56 307 52 294 Q49 282 64 269 " +
      "Q74 259 74 242 Q70 224 82 215 Q94 206 82 194 " +
      "Q70 184 82 182 Q100 182 99 160 Q99 147 82 141 " +
      "Q68 136 48 140 L43 134 Q64 131 76 132 Q94 131 94 117 " +
      "Q92 104 76 99 Q62 94 57 91 Q68 90 88 104 " +
      "Q109 109 117 93 Q124 76 106 65 Q96 59 100 55 " +
      "Q118 62 125 70 Q138 77 153 64 Q165 56 163 39 Q172 30 192 18Z",
  );
  canvas.drawShape(
    0xffb4b994,
    "M98 147 Q112 123 143 131 Q161 137 183 121 Q218 103 240 117 " +
      "Q224 131 204 142 Q183 150 176 168 Q163 191 134 193 Q111 190 99 174Z " +
      "M82 231 Q100 214 125 224 Q148 229 176 214 Q202 204 213 222 " +
      "Q200 230 187 248 Q169 265 141 262 Q116 259 105 279 " +
      "Q88 299 66 298 Q62 281 76 269 Q84 252 82 231Z " +
      "M184 298 Q220 286 227 308 Q227 333 199 339 Q176 346 170 360 " +
      "Q159 380 133 368 Q120 363 118 353 Q151 351 160 334 Q168 313 184 298Z " +
      "M136 408 Q155 397 179 409 Q193 415 209 407 Q205 421 180 424 " +
      "Q162 432 148 422Z",
  );
  canvas.drawShape(
    0xffccd0a5,
    "M101 158 Q117 142 136 146 Q160 151 176 135 Q164 155 146 155 " +
      "Q123 153 110 164Z M78 272 Q91 262 104 260 Q112 257 117 253 " +
      "Q116 265 103 269 Q87 276 78 272Z M177 335 Q188 324 201 324 " +
      "Q211 320 218 308 Q219 323 204 331 Q190 331 177 335Z",
  );
  canvas.drawShape(
    0xff9c96a5,
    "M265 105 Q274 87 292 87 Q310 96 297 113 Q287 123 294 134 " +
      "Q280 129 269 119Z M98 390 Q107 379 124 386 Q141 389 149 399 " +
      "Q134 398 122 398 Q112 394 98 390Z " +
      "M219 367 Q241 350 266 354 Q273 366 252 378 Q238 385 223 386Z",
  );

  // The blue edge of the ice cap and the channels it leaves in the rock.
  canvas.drawShape(
    0xff9ab9c8,
    "M200 98 Q205 78 228 64 Q241 56 243 43 Q252 34 263 41 " +
      "Q270 45 269 56 Q264 71 252 76 Q233 87 229 105 " +
      "Q224 113 211 113 Q202 112 200 98Z",
  );
  canvas.drawShape(
    0xffdfeef0,
    "M204 97 Q208 80 232 65 Q245 57 247 44 Q251 38 258 42 " +
      "Q266 43 265 54 Q260 68 249 73 Q232 85 227 101 " +
      "Q219 112 209 108 Q205 107 204 97Z",
  );
  canvas.drawShape(
    0xffb5d3dd,
    "M207 96 Q214 81 234 70 Q245 63 251 48 Q252 57 246 64 " +
      "Q236 73 231 81 Q222 90 220 102 L215 107 L215 96Z " +
      "M222 106 Q228 96 228 92 Q231 86 238 83 Q230 97 230 103 Q227 107 222 106Z",
  );
  canvas.drawShape(
    0xff9abfc8,
    "M222 106 Q224 113 219 120 Q213 124 213 131 Q208 134 203 135 " + "Q211 129 210 126 Q214 121 215 114 L216 109Z",
  );

  // Surf on the black-sand south coast.
  canvas.drawShape(
    0xff7e7983,
    "M55 352 Q71 346 80 353 Q94 360 97 379 Q103 396 122 402 " +
      "Q137 406 145 416 Q126 423 105 419 Q85 416 77 401 " +
      "Q68 390 51 384 Q35 378 40 366 Q43 358 55 352Z",
  );
  canvas.drawShape(
    0xffaaa1a4,
    "M54 357 Q71 348 80 360 Q89 370 91 381 Q99 399 122 403 " +
      "Q137 406 141 413 Q123 408 115 410 Q88 402 84 386 " +
      "Q77 366 65 363 Q57 360 54 357Z",
  );
  canvas.drawShape(
    0xcff2f1e8,
    "M45 375 Q52 382 64 386 Q73 390 78 403 Q70 393 62 390 " + "Q49 386 45 375Z M88 413 Q104 419 122 419 Q116 423 105 420Z",
  );

  paintVolcano(canvas);
}

/** A broad volcanic cone with a warm fissure and a curl of steam. */
function paintVolcano(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffc3ccd1,
    "M278 248 Q272 245 273 240 Q275 235 267 234 Q256 232 256 222 " + "Q262 229 269 228 Q281 229 281 236 Q278 242 283 246Z",
  );
  canvas.drawShape(
    0xffdfdfdb,
    "M279 245 Q275 242 277 237 Q277 233 270 232 Q265 232 262 229 " + "Q267 231 272 230 Q280 231 280 236 Q278 241 282 245Z",
  );
  canvas.drawShape(
    0xff89838e,
    "M239 318 Q247 302 255 284 Q262 271 267 254 " +
      "Q274 246 285 248 Q294 249 297 261 Q304 275 307 290 " +
      "Q312 304 324 316 Q312 326 294 328 Q266 336 239 318Z",
  );
  canvas.drawShape(
    0xff746879,
    "M284 252 Q294 249 297 261 Q303 274 305 289 Q313 304 324 316 " +
      "Q308 324 297 326 Q285 321 280 302 Q278 287 284 273Z",
  );
  canvas.drawShape(
    0xffa79aa2,
    "M265 260 Q266 255 273 252 L282 254 Q278 265 268 275 Q264 289 254 300 " + "Q249 306 243 311 Q253 293 258 277Z",
  );
  canvas.drawShape(0xff5e5468, "M266 254 Q269 247 283 247 Q291 247 294 253 " + "Q290 259 279 258 Q271 259 266 254Z");
  canvas.drawShape(
    0xffe19a7d,
    "M272 253 Q279 250 287 252 Q283 257 286 265 Q288 273 284 278 " + "Q279 287 283 296 Q275 290 278 281 Q284 269 278 262 L278 256Z",
  );
  canvas.drawShape(0xffa37985, "M258 311 Q273 313 284 309 Q288 320 308 320 Q294 330 275 325 " + "Q263 323 252 317Z");
}

/** An Atlantic puffin on a grassy basalt ledge, shared with the stamp. */
export function paintIcelandPuffin(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xff98bcc4,
    "M3 72 Q15 65 25 68 Q53 71 72 65 Q85 64 92 72 " + "Q85 83 59 82 Q43 88 16 81 Q4 79 3 72Z",
  );
  canvas.drawShape(
    0xff777582,
    "M9 62 L22 59 L24 54 L40 54 L46 58 L60 56 L84 61 " + "L78 73 L62 79 L52 77 L37 80 L22 77 L11 72Z",
  );
  canvas.drawShape(
    0xff9c989e,
    "M15 62 L24 62 L24 75 L18 73Z M28 61 L36 59 L36 77 L29 75Z " + "M48 60 L55 59 L55 77 L49 76Z M66 59 L75 61 L73 74 L66 76Z",
  );
  canvas.drawShape(
    0xffacb88b,
    "M6 63 Q12 58 21 59 Q29 50 43 54 Q49 49 58 53 Q77 53 87 61 " +
      "Q77 65 66 63 Q61 62 57 66 Q47 63 39 65 Q27 64 19 67Z",
  );
  canvas.drawShape(0xffde9164, "M37 61 L34 64 L36 66 L49 66 L51 64 L45 61Z " + "M55 62 L52 65 L56 68 L68 66 L66 63Z");
  canvas.drawShape(
    0xff494a5c,
    "M27 39 Q19 32 22 20 Q24 8 35 6 Q47 2 55 9 " +
      "Q62 14 62 24 Q63 29 69 35 Q74 42 73 53 Q78 56 84 56 " +
      "Q83 62 74 63 Q65 61 60 65 Q44 69 33 61 Q22 54 27 39Z",
  );
  canvas.drawShape(
    0xfff5eee2,
    "M23 21 Q24 13 33 14 Q39 10 46 15 Q54 19 51 27 " +
      "Q47 34 36 35 Q27 35 23 29Z " +
      "M30 37 Q43 41 51 36 Q62 38 64 53 Q66 62 55 65 " +
      "Q42 66 34 60 Q25 53 30 37Z",
  );
  canvas.drawShape(
    0xff636479,
    "M53 35 Q64 33 69 45 Q71 54 64 59 Q59 61 56 54 " + "Q52 46 53 35Z M29 10 Q39 4 49 10 Q42 8 35 12Z",
  );
  canvas.drawShape(0xffce725e, "M28 23 Q20 20 16 25 L10 32 Q13 37 22 36 Q27 34 30 28Z");
  canvas.drawShape(0xfff4ad68, "M25 24 Q20 23 17 26 L11 32 Q14 34 18 34 Q23 32 25 24Z");
  canvas.drawShape(0xffaa5d58, "M29 20 L34 17 L35 22 L31 25Z");
  canvas.drawCircle([32, 23], 2.1, { color: 0xff353748 });
  canvas.drawCircle([31.5, 22.5], 0.7, { color: 0xffffffff });
}

export const icelandScenery: IslandScenery = {
  shallows: paintIcelandShallows,
  ground: paintIcelandLand,
  landmark: (canvas) => paintIcelandPuffin(canvas),
};
