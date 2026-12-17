/**
 * Jamaica's scenery, from Ella Mobile's `jamaica_scenery.dart`, shape for
 * shape. Map points, as its shoreline.
 */

import type { ArtPath } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

/** The pale reef shelf follows the bays, with foam on the seaward side. */
export function paintJamaicaShallows(canvas: ArtCanvas, shore: ArtPath): void {
  canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", color: 0x9985cec0, strokeWidth: 33 });
  canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", color: 0xcc92dac4, strokeWidth: 19 });
  canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", color: 0xddf5fbde, strokeWidth: 7 });
  canvas.drawShape(
    0xbff4ffeb,
    "M39 153 Q32 170 37 182 Q29 173 34 161Z " +
      "M42 224 Q40 241 49 254 Q39 247 38 237Z " +
      "M50 278 Q46 298 55 312 Q45 303 46 290Z " +
      "M334 153 Q351 167 354 186 Q346 169 334 160Z " +
      "M277 320 Q289 329 306 321 Q293 332 281 327Z " +
      "M262 383 Q274 395 267 409 Q270 395 262 389Z",
  );
}

/** A ribbon of sand beside the headlands and the folded Blue Mountains. */
export function paintJamaicaLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffe9bc80,
    "M107 57 Q100 95 83 120 Q50 157 66 201 Q79 227 69 252 " +
      "Q66 282 87 312 Q111 343 117 373 Q121 397 162 427 " +
      "Q178 440 223 443 L189 473 L25 399 L27 118Z " +
      "M284 100 Q305 126 294 164 Q288 193 304 219 " +
      "Q318 246 288 263 Q307 288 277 302 L337 325 L375 155Z",
  );
  canvas.drawShape(
    0xfff9e9bc,
    "M102 113 Q74 148 82 174 Q93 200 81 225 Q71 255 97 289 " +
      "Q110 309 104 331 Q88 312 79 290 Q61 260 69 234 " +
      "Q81 200 71 182 Q57 158 80 136Z " +
      "M123 383 Q141 403 173 417 Q201 426 234 412 " +
      "Q212 432 185 434 Q158 431 123 399Z",
  );
  canvas.drawShape(
    0xffb4cd87,
    "M129 56 Q161 52 191 27 Q217 16 239 45 Q259 70 278 81 " +
      "Q305 95 293 134 Q279 160 291 175 Q313 197 292 223 " +
      "Q278 244 283 259 Q289 278 263 291 Q246 302 244 325 " +
      "Q230 344 235 362 Q254 386 228 401 Q200 419 174 404 " +
      "Q139 385 136 362 Q132 345 116 334 Q92 307 101 280 " +
      "Q109 257 103 238 Q98 227 106 215 Q117 198 111 171 " +
      "Q101 143 130 122 Q145 110 134 90 Q124 72 129 56Z",
  );
  canvas.drawShape(
    0xff8fb774,
    "M166 71 Q187 64 215 74 Q250 83 279 113 Q293 139 282 163 " +
      "Q267 184 277 202 Q283 218 271 242 Q257 268 269 279 " +
      "Q240 297 230 320 Q217 348 238 383 Q208 408 181 392 " +
      "Q165 382 165 359 Q167 337 149 323 Q126 306 140 276 " +
      "Q158 245 148 220 Q133 185 149 160 Q170 134 159 114 " +
      "Q147 93 166 71Z",
  );
  canvas.drawShape(
    0xff789f70,
    "M176 35 Q186 23 198 30 Q209 32 222 26 Q238 29 251 49 " +
      "Q263 66 286 77 Q309 94 300 117 Q292 127 270 126 " +
      "Q246 110 229 109 Q201 105 193 89 Q181 72 154 70 " +
      "Q160 52 176 35Z " +
      "M226 200 Q247 171 274 178 Q298 188 304 209 Q300 230 281 243 " +
      "Q270 255 275 268 Q240 274 222 256 Q207 232 226 200Z " +
      "M107 285 Q122 260 144 269 Q151 279 137 301 " +
      "Q127 314 132 332 Q99 316 107 285Z " +
      "M145 363 Q154 337 176 341 Q188 357 181 376 " +
      "Q176 387 192 396 Q161 395 145 363Z",
  );
  canvas.drawShape(
    0xff568c77,
    "M180 77 Q195 57 209 46 L222 39 L236 52 L253 58 " +
      "L269 76 L285 83 Q301 93 302 111 Q280 116 252 106 " +
      "Q228 105 216 89 Q203 91 180 77Z " +
      "M221 222 Q232 206 247 192 L257 184 L268 195 Q288 198 302 213 " +
      "Q287 230 275 236 Q259 243 251 252 Q235 244 221 222Z " +
      "M241 290 Q260 278 277 282 Q266 295 254 307 L240 318Z",
  );
  canvas.drawShape(
    0xff397465,
    "M204 55 L222 39 L230 49 L236 61 L251 71 L263 87 " +
      "Q242 82 228 71 L222 57 L213 63Z " +
      "M247 192 L257 184 L268 195 L283 203 L291 215 " +
      "Q275 214 261 206 L257 197Z " +
      "M270 87 Q291 89 302 111 L286 111Z",
  );
  canvas.drawShape(
    0xffb7d3a0,
    "M167 63 Q182 55 191 57 L185 61 Q176 60 167 66Z " +
      "M235 82 Q251 87 269 87 Q251 93 237 88Z " +
      "M215 241 Q222 249 232 252 Q223 255 215 248Z " +
      "M144 246 Q158 246 176 238 Q169 249 149 251Z " +
      "M202 333 Q218 326 223 316 Q220 332 202 338Z " +
      "M200 389 Q214 384 225 372 Q224 385 209 391Z",
  );
  // Wet sand and a narrow line of surf trace the yellow beach.
  canvas.drawShape(
    0xfffff6ce,
    "M50 157 Q45 174 57 191 Q64 201 57 220 Q52 235 63 255 " +
      "Q58 240 62 224 Q71 201 61 187 Q53 171 55 150Z " +
      "M78 338 Q74 353 92 365 Q108 377 111 390 Q108 370 97 360 " +
      "Q85 351 85 342Z M78 338 Q68 311 67 294 Q65 276 71 265 " +
      "Q59 279 63 298 Q66 317 78 338Z",
  );
  for (const [x, y, scale] of [
    [137.0, 95.0, 0.65],
    [170.0, 106.0, 0.5],
    [275.0, 145.0, 0.72],
    [109.0, 257.0, 0.77],
    [94.0, 284.0, 0.59],
    [237.0, 287.0, 0.65],
    [224.0, 349.0, 0.64],
    [213.0, 402.0, 0.55],
    [163.0, 394.0, 0.49],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    palm(canvas);
    canvas.restore();
  }
}

/** The same miniature scene is used on the map, in recaps and on the stamp. */
export function paintJamaicaSprinter(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xfff6da9a,
    "M3 55 Q21 47 43 55 Q69 65 97 61 Q116 57 129 67 " + "Q121 89 102 93 Q74 101 46 95 Q18 96 6 81 Q0 72 3 55Z",
  );
  canvas.drawShape(0xffffe8b2, "M6 72 Q27 76 48 80 Q78 86 105 75 Q89 90 62 90 " + "Q30 88 10 80Z");
  canvas.drawShape(0xffdeb479, "M30 86 Q53 79 85 81 Q107 82 111 87 Q97 94 67 94 " + "Q37 94 30 86Z");
  canvas.save();
  canvas.translate(22, 66);
  palm(canvas);
  canvas.restore();
  canvas.save();
  canvas.translate(119, 68);
  canvas.scale(0.62);
  palm(canvas);
  canvas.restore();

  // Paint the far arm and leg first so the two limbs read at stamp size.
  canvas.drawShape(
    0xff753f35,
    "M67 28 Q72 24 77 30 L85 37 L94 30 Q102 27 101 32 " +
      "Q99 36 94 38 L85 47 Q82 49 79 46 L69 38Z " +
      "M63 52 Q69 49 73 54 L63 68 Q60 72 55 70 L36 66 " +
      "L32 64 L33 59 L55 61Z",
  );
  canvas.drawShape(0xff492c32, "M35 60 L33 66 L29 72 Q26 73 25 70 L27 60 " + "Q29 56 33 57Z");
  // Forward knee and the near foot, with daylight under the runner.
  canvas.drawShape(
    0xffa45d43,
    "M64 52 Q73 50 77 54 L87 58 Q94 61 90 67 L79 82 " + "L75 84 L71 81 L80 66 L66 63 Q60 60 64 52Z",
  );
  canvas.drawShape(0xff392c33, "M72 80 Q76 82 79 81 L87 83 Q91 84 90 87 " + "Q83 89 73 87 Q70 86 71 83Z");
  canvas.drawShape(
    0xfffff1cb,
    "M25 70 Q28 73 30 70 L32 69 L29 74 Q25 75 25 70Z " + "M72 87 Q84 90 90 86 L89 89 Q81 92 73 89Z",
  );
  canvas.drawShape(0xff283e38, "M61 47 L77 50 L73 55 L77 56 L71 65 L63 62 L61 66 " + "L53 61 Q53 55 61 47Z");
  // The gold singlet and green flash echo Jamaica's sporting colours.
  canvas.drawShape(0xfff1c84b, "M64 27 Q73 24 80 30 Q82 35 79 40 L73 53 " + "Q64 54 57 49 Q61 40 64 27Z");
  canvas.drawShape(0xff2d7655, "M79 30 Q83 33 79 42 L75 51 L68 53 L73 42 " + "Q76 38 77 31Z");
  canvas.drawShape(
    0xffa96348,
    "M67 30 Q70 29 71 33 Q73 36 70 40 L60 48 L50 44 " +
      "Q46 44 44 41 Q44 38 48 38 L59 41 L65 32Z " +
      "M76 25 L79 19 L86 23 L82 31 Q77 33 76 25Z " +
      "M78 12 Q82 5 90 8 Q95 10 95 16 L98 19 L95 21 " +
      "L94 25 Q91 29 85 25 L81 22 Q75 22 76 18Z",
  );
  canvas.drawShape(
    0xff402d34,
    "M75 17 Q74 10 78 8 Q80 3 87 5 Q93 5 95 10 " +
      "Q97 13 95 15 L91 12 Q86 15 83 14 L83 20 L80 21 " +
      "L79 17Z M91 17 L94 17 L94 18 L91 18Z",
  );
  canvas.drawShape(
    0xfff8ecc4,
    "M30 76 Q36 72 42 73 L43 75 Q36 75 30 78Z " + "M27 84 Q32 81 36 82 L34 84Z M45 79 L51 77 L50 80Z",
  );
}

function palm(canvas: ArtCanvas): void {
  canvas.drawShape(0xffd4b473, "M-8 2 Q-4 -2 5 -2 Q12 -1 12 2 Q3 6 -8 2Z");
  canvas.drawShape(0xff846849, "M0 2 Q4 -10 2 -22 L5 -23 Q9 -11 4 3Z");
  canvas.drawShape(
    0xff367556,
    "M4 -21 Q-4 -28 -14 -18 Q-12 -27 -4 -27 " +
      "Q-9 -32 -14 -31 Q-6 -35 2 -28 Q4 -36 13 -36 " +
      "Q8 -32 8 -26 Q17 -32 25 -23 Q16 -27 9 -23 " +
      "Q18 -22 21 -13 Q13 -19 7 -19 Q9 -14 7 -9 " +
      "Q5 -16 4 -20 Q-3 -16 -6 -11 Q-8 -18 4 -21Z",
  );
  canvas.drawShape(
    0xff72a65f,
    "M-13 -19 Q-8 -28 1 -25 Q-6 -25 -13 -19Z " +
      "M4 -26 Q5 -33 12 -35 Q8 -31 6 -26Z " +
      "M10 -25 Q18 -30 24 -24 Q15 -27 10 -25Z",
  );
}

export const jamaicaScenery: IslandScenery = {
  shallows: paintJamaicaShallows,
  ground: paintJamaicaLand,
  landmark: (canvas, bounds) => {
    canvas.scale((bounds.right - bounds.left) / 130);
    paintJamaicaSprinter(canvas);
  },
};
