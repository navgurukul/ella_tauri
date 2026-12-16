/**
 * Mauritius' scenery, from Ella Mobile's `mauritius_scenery.dart`, shape for
 * shape. Map points, as its shoreline.
 */

import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

/** The shelf curls around the western peninsula and breaks at the inlets. */
export function paintMauritiusShallows(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffaedadc,
    "M85 92 Q96 72 104 59 Q116 23 148 16 Q169 2 191 0 " +
      "Q240 -6 266 32 Q283 60 302 67 Q322 77 324 100 Q328 116 343 123 " +
      "Q360 144 357 168 Q350 190 358 206 Q370 233 349 260 " +
      "Q336 273 350 287 Q360 309 335 330 Q327 339 326 353 " +
      "Q321 367 306 378 Q298 393 285 406 Q263 433 228 444 " +
      "Q209 466 180 453 Q154 439 129 440 Q108 442 88 426 " +
      "Q68 441 49 433 Q22 424 25 399 Q26 379 48 375 Q58 372 46 359 " +
      "Q27 346 26 313 Q28 293 23 278 Q15 254 31 230 Q26 213 25 198 " +
      "Q25 168 47 153 Q55 141 55 123 Q58 105 85 92Z " +
      "M300 39 Q321 19 344 35 Q358 46 347 59 Q335 72 311 68 Q292 63 300 39Z",
  );
  canvas.drawShape(
    0xffc5e9dd,
    "M87 102 Q109 86 116 62 Q126 34 154 26 Q174 14 191 11 " +
      "Q230 3 252 33 Q269 62 296 73 Q311 83 313 102 Q318 121 337 132 " +
      "Q348 148 342 168 Q337 188 349 207 Q361 233 342 256 " +
      "Q327 270 340 287 Q352 306 328 325 Q318 340 319 353 " +
      "Q308 367 297 374 Q286 399 271 413 Q249 432 221 435 " +
      "Q205 451 184 447 Q155 435 125 432 Q102 432 91 416 " +
      "Q74 433 54 427 Q32 420 32 404 Q32 387 54 381 Q67 375 56 361 " +
      "Q38 347 34 317 Q37 290 31 273 Q25 251 40 230 Q31 205 34 187 " +
      "Q36 168 54 155 Q64 141 64 126 Q67 113 87 102Z " +
      "M306 47 Q320 34 337 44 Q345 53 332 59 Q319 65 309 59 Q301 55 306 47Z",
  );
  canvas.drawShape(
    0xffddf5e9,
    "M38 408 Q43 421 64 423 Q54 428 44 421 Q37 418 38 408Z " +
      "M75 427 Q100 416 109 420 Q119 426 130 426 Q110 430 100 426 Q87 429 75 427Z " +
      "M335 142 Q348 155 341 168 Q344 155 335 142Z " +
      "M344 218 Q355 230 345 244 Q348 230 344 218Z " +
      "M53 347 Q64 352 71 363 Q69 371 65 372 Q66 361 53 347Z " +
      "M74 130 Q76 115 91 111 Q81 119 74 130Z",
  );
  canvas.drawShape(
    0xbfffffff,
    "M79 54 Q90 57 99 52 Q104 50 112 52 Q103 53 98 56 Q88 60 79 55Z " +
      "M308 109 Q324 112 330 104 Q335 101 341 104 Q334 104 331 108 Q322 115 308 110Z " +
      "M354 181 Q362 182 369 178 Q376 177 382 180 Q375 180 369 182 Q362 186 354 182Z " +
      "M12 222 Q21 224 27 219 Q33 217 37 221 Q31 220 27 224 Q21 227 12 223Z " +
      "M8 336 Q23 338 28 333 Q33 330 38 333 Q32 333 28 337 Q22 342 8 337Z " +
      "M271 426 Q281 428 289 421 Q293 418 301 420 Q293 421 289 426 Q279 432 271 428Z",
  );
}

/** Woodland and slopes, clipped to the land so the sand rim stays open. */
export function paintMauritiusLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffc2d4a0,
    "M83 129 Q102 114 109 94 Q119 56 154 47 Q173 42 188 28 " +
      "Q204 18 226 28 Q245 37 248 57 Q254 77 283 86 Q299 95 303 118 " +
      "Q307 132 320 147 Q335 165 318 186 Q312 201 326 217 " +
      "Q336 234 316 247 Q302 260 312 278 Q321 292 306 306 " +
      "Q294 321 299 339 Q290 354 270 365 Q256 387 242 402 " +
      "Q230 408 207 422 Q192 430 177 418 Q158 409 133 412 " +
      "Q112 412 104 395 Q88 380 89 365 Q85 350 67 342 Q50 333 54 303 " +
      "Q60 278 54 261 Q50 248 60 230 Q58 208 52 196 Q47 177 65 169 " +
      "Q79 156 83 129Z",
  );
  canvas.drawShape(
    0xffa9c695,
    "M110 111 Q112 82 139 72 Q153 68 165 72 Q185 79 195 68 " +
      "Q208 51 232 64 Q219 72 212 89 Q204 107 182 108 " +
      "Q151 104 130 123 Q119 134 108 137Z " +
      "M242 77 Q270 81 290 106 Q304 115 302 139 Q287 119 274 115 " +
      "Q251 107 242 90Z " +
      "M193 247 Q212 217 237 204 Q273 191 286 156 Q299 173 282 195 " +
      "Q265 221 243 224 Q216 229 202 254Z " +
      "M160 368 Q163 354 182 351 Q204 347 225 328 Q225 342 211 353 " +
      "Q202 360 183 366 Q169 370 162 382Z",
  );
  canvas.drawShape(
    0xffdee2ad,
    "M125 62 Q153 48 169 48 Q178 46 191 37 Q180 52 165 56 Q146 58 125 66Z " +
      "M255 60 Q268 75 287 82 Q302 88 301 100 Q290 89 269 84 Q258 79 255 60Z " +
      "M313 205 Q327 215 327 230 Q322 239 313 244 Q315 229 307 212Z " +
      "M55 286 Q62 307 58 322 Q65 340 83 347 Q63 345 55 332 Q48 319 51 302Z " +
      "M242 397 Q256 387 268 365 Q267 382 254 399 Q245 410 233 411Z",
  );

  // Chamarel's forested escarpment and bright falling water.
  canvas.drawShape(
    0xffa0b68e,
    "M219 278 Q230 263 245 266 Q270 251 289 260 " + "Q309 269 302 290 Q310 306 295 320 Q280 335 254 335 Q235 333 225 314Z",
  );
  canvas.drawShape(
    0xff708775,
    "M225 289 Q239 270 252 274 Q269 265 285 269 " + "Q300 272 298 286 Q284 288 272 302 Q258 315 237 307 Q229 304 225 289Z",
  );
  canvas.drawShape(
    0xff586c6a,
    "M231 291 Q246 285 257 282 Q271 277 289 277 " + "Q282 290 283 307 Q276 320 262 324 Q248 320 243 311Z",
  );
  canvas.drawShape(0xffb5ad94, "M244 291 L254 287 L251 302 L244 305Z " + "M276 282 L289 279 L282 291 L278 302 L274 305Z");
  canvas.drawShape(
    0xff70b6ad,
    "M241 320 Q252 313 266 316 Q278 314 290 309 " + "Q304 310 295 321 Q283 334 262 337 Q249 339 238 334 Q230 326 241 320Z",
  );
  canvas.drawShape(
    0xffbde7da,
    "M260 279 Q266 278 273 278 Q267 289 269 298 " + "Q272 311 263 322 Q256 325 249 323 Q259 316 259 306 Q259 292 260 279Z",
  );
  canvas.drawShape(
    0xfff0f9e5,
    "M263 279 L268 279 Q264 291 266 297 Q268 309 260 319 " +
      "Q257 322 253 322 Q261 313 261 300Z M250 328 Q261 332 276 324 " +
      "Q271 330 263 332 Q254 334 250 328Z",
  );
  canvas.drawShape(
    0xff85a784,
    "M223 286 Q227 274 242 274 Q248 268 254 273 " +
      "Q249 276 245 280 Q234 280 223 286Z M276 269 Q288 262 296 270 " +
      "Q302 275 298 281 Q290 272 276 274Z M280 317 Q288 309 296 310 " +
      "Q292 317 280 317Z",
  );
}

/** A coastal profile of Le Morne Brabant's flat summit and wooded slopes. */
export function paintMauritiusPeninsula(canvas: ArtCanvas): void {
  canvas.drawShape(0xa89aab8b, "M46 405 Q60 393 77 393 Q93 393 111 407 " + "Q103 419 77 418 Q58 420 46 410Z");
  canvas.drawShape(
    0xff819484,
    "M49 405 Q58 398 63 388 L68 368 L76 364 " + "Q82 360 91 365 L102 367 L106 377 Q109 387 121 401 " + "Q110 411 88 412 Q64 416 49 405Z",
  );
  canvas.drawShape(
    0xff657975,
    "M70 369 Q81 362 92 367 L102 368 L105 380 " + "Q104 393 90 399 L78 399 Q82 388 77 382Z",
  );
  canvas.drawShape(
    0xffb1b095,
    "M75 368 Q82 364 91 368 L101 369 L99 373 " + "L87 372 L83 381 L76 378Z M96 379 L101 376 L99 386 L93 391Z",
  );
  canvas.drawShape(
    0xffa5bd93,
    "M50 405 Q61 397 76 396 Q82 399 91 397 " + "Q103 391 110 391 L121 402 Q111 412 85 413 Q64 416 50 405Z",
  );
}

/** Clusters of low woodland along the shoulders, clear of the trail. */
export function paintMauritiusTrees(canvas: ArtCanvas): void {
  for (const [x, y, scale] of [
    [133.0, 85.0, 0.75],
    [153.0, 97.0, 0.56],
    [301.0, 121.0, 0.6],
    [71.0, 219.0, 0.53],
    [315.0, 258.0, 0.72],
    [96.0, 346.0, 0.65],
    [263.0, 373.0, 0.6],
    [245.0, 392.0, 0.48],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    canvas.drawShape(0x4778886e, "M-16 1 Q-12 -5 4 -3 Q19 -5 23 2 Q19 10 2 9 Q-10 8 -16 1Z");
    canvas.drawShape(0xff998565, "M-3 4 L-2 -17 L2 -18 L4 4Z");
    canvas.drawShape(
      0xff698c76,
      "M-22 -13 Q-24 -22 -16 -25 Q-17 -33 -7 -34 " +
        "Q-3 -42 6 -39 Q14 -39 16 -31 Q25 -28 23 -19 Q27 -13 18 -10 " +
        "Q3 -6 -4 -9 Q-18 -6 -22 -13Z",
    );
    canvas.drawShape(
      0xff9db88b,
      "M-19 -18 Q-21 -24 -13 -27 Q-15 -33 -6 -32 " +
        "Q-4 -39 4 -37 Q10 -36 12 -31 Q4 -33 0 -26 Q-6 -26 -9 -22 Q-15 -24 -19 -18Z " +
        "M13 -28 Q23 -25 21 -19 Q17 -22 12 -22Z",
    );
    canvas.restore();
  }
}

/** Chamarel's coloured earth in the map landmark and the earned stamp. */
export function paintMauritiusColouredEarth(canvas: ArtCanvas): void {
  canvas.save();
  canvas.translate(-85, -199);
  canvas.drawShape(
    0xffc58671,
    "M92 247 Q98 231 111 231 Q121 229 132 220 " + "Q142 214 151 218 Q161 223 162 237 Q157 252 135 257 Q106 264 92 247Z",
  );
  canvas.drawShape(
    0xffebb781,
    "M95 244 Q111 237 122 241 Q138 245 159 230 " + "Q163 237 159 243 Q141 253 123 250 Q107 248 95 251Z",
  );
  canvas.drawShape(
    0xffa17d9c,
    "M101 252 Q113 250 125 253 Q141 255 156 246 " +
      "Q148 256 128 259 Q111 260 101 252Z M128 223 Q142 213 152 219 " +
      "Q158 222 159 226 Q146 221 137 227Z",
  );
  canvas.drawShape(
    0xffffd39c,
    "M100 238 Q107 230 118 233 Q132 234 141 226 " + "Q151 222 157 229 Q143 225 135 234 Q124 241 100 238Z",
  );
  canvas.drawShape(
    0xffaa655d,
    "M104 242 Q116 239 126 244 Q138 246 153 238 " + "Q145 245 136 247 Q126 248 120 245 Q113 242 104 244Z",
  );
  canvas.restore();
}

/** How Mobile's map paints Mauritius (`island_landmark.dart`). */
export const mauritiusScenery: IslandScenery = {
  shallows: (canvas) => paintMauritiusShallows(canvas),
  ground: paintMauritiusLand,
  bank: (canvas) => {
    paintMauritiusPeninsula(canvas);
    paintMauritiusTrees(canvas);
  },
  landmark: (canvas) => paintMauritiusColouredEarth(canvas),
};
