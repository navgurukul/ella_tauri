/**
 * Japan's scenery, from Ella Mobile's `japan_scenery.dart`, shape for shape.
 * Map points, as its shoreline.
 */

import type { ArtPath } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

export function paintJapanShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [23.0, 0x5c8dbbc8],
    [12.0, 0xb898c6cb],
    [4.0, 0xeaf4efda],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xc8ecf5ed,
    "M65 127 Q60 135 51 138 Q55 132 65 127Z " +
      "M347 116 Q357 127 354 135 Q352 126 347 116Z " +
      "M314 253 Q323 250 328 244 Q326 253 314 253Z " +
      "M27 334 Q31 328 37 327 Q33 333 27 334Z " +
      "M277 360 Q287 356 294 356 Q286 361 277 360Z " +
      "M111 440 Q124 444 130 442 Q122 447 111 440Z",
  );
}

export function paintJapanLand(canvas: ArtCanvas): void {
  // Overlapping foothills follow the main island's curve, leaving warmer
  // coastal flats at each inlet.
  canvas.drawShape(
    0xff93aa7c,
    "M187 22 Q210 12 229 30 Q247 43 264 40 Q282 36 284 55 " +
      "Q283 72 305 87 Q323 99 314 116 Q302 133 320 146 " +
      "Q336 166 314 177 Q290 183 282 199 Q275 211 288 224 " +
      "Q288 236 272 245 Q258 260 267 271 Q276 281 252 286 " +
      "Q220 282 198 303 Q178 323 197 347 Q207 363 195 380 " +
      "Q188 394 209 408 Q220 422 202 433 Q189 438 172 418 " +
      "Q161 407 147 413 Q129 415 124 399 Q121 387 103 386 " +
      "Q90 383 92 366 Q89 358 72 349 Q59 337 76 329 " +
      "Q94 320 92 304 Q86 293 110 281 Q129 269 125 253 " +
      "Q122 239 142 229 Q164 215 144 197 Q128 183 106 189 " +
      "Q78 201 59 183 Q49 173 64 160 Q88 154 92 137 " +
      "Q96 117 120 117 Q148 111 157 89 Q164 74 164 59 " +
      "Q162 44 180 37Z " +
      "M323 28 Q337 24 348 35 Q351 45 336 47 Q322 52 322 41Z " +
      "M266 330 Q280 319 293 325 Q297 333 280 339 Q267 347 264 339Z",
  );
  canvas.drawShape(
    0xff72947c,
    "M173 57 Q180 42 191 36 Q207 25 224 38 Q235 48 221 63 " +
      "Q211 78 187 76 Q175 72 173 57Z " +
      "M307 88 Q327 101 314 117 Q304 127 310 137 Q289 132 290 117 " +
      "Q296 105 284 94 Q280 83 292 82Z " +
      "M309 173 Q277 174 262 190 Q245 204 236 198 Q223 189 234 173 " +
      "Q247 156 267 159 Q285 165 296 153 Q309 149 316 157Z " +
      "M161 225 Q182 205 204 222 Q216 232 205 250 Q194 266 165 266 " +
      "Q149 266 140 281 Q128 283 132 268 Q140 244 161 225Z " +
      "M221 264 Q241 254 251 272 Q244 282 221 288 Q209 290 204 285Z " +
      "M71 347 Q92 328 113 342 Q126 353 112 363 Q99 374 88 360Z " +
      "M163 368 Q171 355 190 364 Q194 377 184 388 Q176 396 190 405 " +
      "Q199 416 189 422 Q176 418 167 404 Q157 392 163 368Z",
  );
  canvas.drawShape(
    0xffb8bd85,
    "M216 86 Q242 67 264 80 Q277 90 270 105 Q262 119 240 117 " +
      "Q207 115 216 86Z " +
      "M171 195 Q184 186 197 195 Q203 202 196 210 Q180 209 164 215Z " +
      "M253 213 Q276 201 286 219 Q280 237 264 240 Q247 238 253 213Z " +
      "M151 289 Q173 268 195 278 Q201 285 192 302 Q181 318 184 331 " +
      "Q170 338 154 324 Q139 309 151 289Z " +
      "M110 376 Q126 361 142 374 Q148 381 141 396 Q126 401 118 392Z",
  );
  // Lakes and their reflected banks.
  canvas.drawShape(
    0xff6eadb1,
    "M182 267 Q193 256 208 257 Q214 259 210 265 Q204 270 198 269 " +
      "Q186 269 181 276 Q175 276 182 267Z " +
      "M146 352 Q153 340 164 339 Q169 345 159 350 Q148 355 145 363Z",
  );
  canvas.drawShape(
    0xffc1d8c4,
    "M187 268 Q195 262 204 262 Q198 266 187 268Z " + "M151 351 Q156 344 163 343 Q158 348 151 351Z",
  );
  for (const [x, y, scale] of [
    [282.0, 74.0, 0.82],
    [301.0, 151.0, 0.65],
    [138.0, 233.0, 0.91],
    [130.0, 252.0, 0.68],
    [270.0, 264.0, 0.77],
    [74.0, 342.0, 0.89],
    [88.0, 351.0, 0.62],
    [201.0, 371.0, 0.78],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    cherryTree(canvas);
    canvas.restore();
  }
}

function cherryTree(canvas: ArtCanvas): void {
  canvas.drawShape(0xff708b69, "M-10 3 Q-2 -1 10 2 Q12 5 3 6 Q-7 7 -10 3Z");
  canvas.drawShape(0xff795c53, "M-2 4 L-1 -6 L-6 -12 L-4 -13 L1 -9 L4 -15 L6 -14 " + "L3 -7 L2 4Z");
  canvas.drawShape(
    0xffca7f88,
    "M-12 -13 Q-16 -20 -9 -23 Q-7 -28 1 -25 Q9 -28 12 -21 " +
      "Q19 -17 12 -11 Q10 -6 4 -8 Q0 -4 -5 -9 Q-12 -7 -12 -13Z",
  );
  canvas.drawShape(
    0xffeba8a8,
    "M-11 -18 Q-9 -23 -5 -21 Q-3 -26 3 -23 Q7 -25 10 -20 " +
      "Q14 -17 10 -15 Q5 -18 2 -13 Q-2 -10 -6 -14 Q-12 -13 -11 -18Z",
  );
  canvas.drawShape(
    0xfff4c6bb,
    "M-8 -18 Q-7 -21 -4 -20 Q-1 -22 0 -19 Q-3 -16 -8 -18Z " + "M4 -20 Q7 -22 9 -19 Q8 -16 5 -17Z",
  );
}

/** Fuji at sunrise with a Shinkansen passing below, shared by map and stamp. */
export function paintJapanLandmark(canvas: ArtCanvas): void {
  canvas.drawCircle([110, 28], 24, { color: 0xffdb8e82 });
  canvas.drawShape(
    0xfff3d8b8,
    "M105 23 Q123 21 138 23 Q141 25 137 26 Q121 26 108 28Z " + "M115 34 Q127 33 135 34 Q135 37 130 37 L118 38Z",
  );
  canvas.drawShape(
    0xff638993,
    "M3 80 Q27 67 44 45 Q57 30 64 15 Q69 12 76 15 " +
      "Q84 13 89 16 Q99 41 115 56 Q130 70 150 79 " +
      "Q123 91 78 92 Q30 94 3 80Z",
  );
  canvas.drawShape(
    0xff486c80,
    "M77 15 L89 16 Q100 42 115 56 Q130 70 150 79 " + "Q126 86 104 85 L89 67 L84 55 L82 43 L75 33Z",
  );
  canvas.drawShape(
    0xff80a2a3,
    "M34 71 Q47 53 56 42 L66 32 L64 47 L57 56 L51 74 " + "Q44 81 25 83Z M64 74 L72 51 L77 60 L75 74 L84 85 " + "L58 87Z",
  );
  canvas.drawShape(
    0xfffaf2dd,
    "M45 45 Q58 29 64 15 Q69 12 76 15 Q84 13 89 16 " +
      "Q96 33 106 46 L95 40 L89 44 L83 34 L75 42 L67 36 " +
      "L59 46 L57 40Z",
  );
  canvas.drawShape(0xffd1e2db, "M77 16 L87 17 Q94 32 101 39 L94 36 L89 40 L83 30 L76 35Z");
  canvas.drawShape(
    0xff749776,
    "M3 80 Q15 69 28 73 Q46 81 64 77 Q82 71 97 78 " +
      "Q112 81 128 75 Q140 72 152 79 L153 90 Q124 100 73 101 " +
      "Q37 103 7 94 Q0 90 3 80Z",
  );
  canvas.drawShape(
    0xffa9b982,
    "M6 84 Q20 81 41 86 Q63 90 84 84 Q104 89 133 83 " + "L150 87 Q128 98 91 100 Q41 105 9 93Z",
  );

  // The low viaduct and the light blue stripe keep the train readable at
  // stamp size. The elongated nose leads to the right.
  canvas.drawShape(
    0xff657d70,
    "M8 89 Q83 87 148 77 L150 81 Q102 91 11 94Z " +
      "M27 92 L31 92 L31 99 L27 98Z M59 91 L63 91 L63 101 " +
      "L59 101Z M94 87 L98 86 L98 98 L94 99Z " +
      "M129 83 L133 82 L133 93 L129 94Z",
  );
  canvas.drawShape(
    0xff365e72,
    "M10 76 Q17 74 25 74 L91 69 Q110 67 117 69 " +
      "Q126 71 130 73 Q140 75 148 75 Q154 76 151 80 " +
      "Q147 83 133 84 L23 94 Q11 94 9 90 L8 81 Q8 78 10 76Z",
  );
  canvas.drawShape(
    0xfffcf4df,
    "M12 77 Q18 75 26 75 L91 70 Q108 68 116 70 " +
      "Q124 72 129 74 Q139 77 147 76 Q151 77 149 79 " +
      "Q144 81 134 82 L22 92 Q15 92 11 89 L10 81Z",
  );
  canvas.drawShape(
    0xff5d93aa,
    "M10 86 Q61 84 108 78 Q124 76 131 76 L144 78 " + "Q132 80 110 82 L21 90 Q15 90 11 89Z",
  );
  canvas.drawShape(
    0xff365e72,
    "M19 79 L26 78 L26 82 L19 83Z M32 78 L39 77 L39 81 L32 82Z " +
      "M45 77 L52 76 L52 80 L45 81Z M58 76 L65 75 L65 79 L58 80Z " +
      "M71 75 L78 74 L78 78 L71 79Z M84 74 L91 73 L91 77 L84 78Z " +
      "M105 72 Q114 71 122 74 L126 76 L114 77Z",
  );
}

export const japanScenery: IslandScenery = {
  shallows: paintJapanShallows,
  ground: paintJapanLand,
  landmark: (canvas, bounds) => {
    canvas.scale((bounds.right - bounds.left) / 156);
    paintJapanLandmark(canvas);
  },
};
