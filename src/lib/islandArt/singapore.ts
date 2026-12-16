/**
 * Singapore's scenery, from Ella Mobile's `singapore_scenery.dart`, shape
 * for shape. Map points, as its shoreline.
 */

import type { ArtPath } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

export function paintSingaporeShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [22.0, 0x6597cbd5],
    [12.0, 0xae8fc8cc],
    [4.0, 0xe3f4edd7],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xddf0f6ed,
    "M329 47 Q339 50 343 56 Q334 52 329 51Z " +
      "M361 210 Q357 220 348 226 Q356 217 361 210Z " +
      "M102 225 Q118 221 131 223 Q124 225 112 226Z " +
      "M51 281 Q64 279 70 273 Q68 279 62 282Z " +
      "M304 318 Q314 315 325 316 Q316 319 304 318Z " +
      "M83 422 Q92 426 99 426 Q93 429 83 422Z",
  );
}

export function paintSingaporeLand(canvas: ArtCanvas): void {
  // A planted strip between the shore and the paved districts.
  canvas.drawShape(
    0xff96b485,
    "M190 19 Q214 11 236 30 Q253 42 277 36 Q289 37 294 55 " +
      "Q303 69 317 72 Q331 79 312 99 Q307 112 326 128 " +
      "Q343 142 316 162 Q311 179 329 197 Q339 212 313 219 " +
      "Q286 217 279 245 Q279 260 258 265 Q234 276 236 298 " +
      "Q236 309 255 324 Q264 341 240 353 Q223 367 236 392 " +
      "Q241 409 221 423 Q200 442 183 427 Q170 413 147 410 " +
      "Q135 408 131 392 Q125 381 109 377 Q91 372 94 356 " +
      "Q94 342 76 336 Q58 332 66 318 Q70 310 85 307 " +
      "Q98 303 96 283 Q96 273 117 267 Q143 266 157 247 " +
      "Q172 226 154 210 Q140 193 112 195 Q89 203 69 187 " +
      "Q48 172 56 156 Q62 148 78 143 Q95 135 94 116 " +
      "Q95 108 112 105 Q124 100 123 85 Q127 72 147 70 " +
      "Q160 67 166 48 Q172 31 190 19Z " +
      "M51 236 Q62 225 77 234 Q82 242 66 246 Q56 246 51 236Z " +
      "M297 360 Q309 349 320 356 Q327 364 314 371 " +
      "Q302 374 297 367Z",
  );
  // City squares lighten the ground around the trail.
  canvas.drawShape(
    0xffddcbac,
    "M176 48 Q190 31 213 40 L241 47 Q252 52 253 66 " +
      "L252 82 Q245 94 228 95 L205 94 Q188 91 180 80Z " +
      "M190 125 Q209 117 225 128 Q238 137 259 135 " +
      "Q274 135 290 146 Q307 159 299 176 Q293 190 275 188 " +
      "Q263 187 248 197 Q231 209 218 197 Q210 190 207 178 " +
      "Q204 168 189 166 Q176 154 190 125Z " +
      "M163 253 Q176 241 200 245 Q214 253 231 251 " +
      "Q244 248 251 260 Q251 273 231 278 Q214 284 205 298 " +
      "Q199 313 181 312 Q164 321 152 310 Q137 299 144 281Z " +
      "M131 347 Q148 333 166 338 Q177 343 194 340 " +
      "Q214 341 219 357 Q219 370 212 380 Q212 390 221 400 " +
      "Q221 416 204 421 Q182 424 176 408 Q172 396 152 395 " +
      "Q133 389 133 372Z",
  );
  canvas.drawShape(
    0xffb2c586,
    "M165 50 Q175 41 184 43 Q188 54 185 69 Q182 80 160 87 " +
      "Q140 91 137 79 Q140 70 154 66Z " +
      "M221 108 Q239 97 259 100 Q270 103 273 116 Q264 123 254 117 " +
      "Q238 114 220 118Z " +
      "M257 198 Q275 181 294 192 Q305 201 293 213 Q274 223 258 216Z " +
      "M98 288 Q112 277 129 289 Q135 302 121 313 " +
      "Q111 326 89 323 Q80 318 90 306Z " +
      "M109 362 Q114 349 130 352 Q140 357 142 371 " +
      "Q141 383 126 382 Q111 377 109 362Z",
  );
  // Narrow paths through the waterfront park.
  canvas.drawShape(
    0xfff0dbb5,
    "M170 92 Q181 85 203 88 Q225 90 245 84 " +
      "Q231 97 204 94 Q180 93 168 99Z " +
      "M183 213 Q191 208 206 214 Q222 220 241 214 " +
      "Q257 210 269 215 Q252 214 239 221 " +
      "Q221 226 204 221 Q189 216 181 220Z " +
      "M114 278 Q138 273 151 260 Q164 251 177 254 " +
      "Q165 258 156 266 Q140 281 115 284Z " +
      "M155 364 Q168 351 189 356 Q203 360 219 350 " +
      "Q212 364 191 362 Q169 359 157 371Z",
  );
  canvas.drawShape(
    0xff78b4af,
    "M172 230 Q181 220 196 224 Q207 229 211 238 " +
      "Q195 245 183 239 Q175 238 168 243Z " +
      "M208 320 Q216 311 225 314 Q234 319 227 327 " +
      "Q220 334 210 331 Q203 328 208 320Z",
  );
  canvas.drawShape(0xffcee1cc, "M177 232 Q184 228 195 230 Q191 233 179 234Z " + "M211 324 Q218 319 224 321 Q220 324 211 324Z");
  skyline(canvas);
  for (const [x, y, scale] of [
    [173.0, 97.0, 0.86],
    [301.0, 109.0, 0.86],
    [305.0, 126.0, 0.68],
    [201.0, 189.0, 0.85],
    [278.0, 244.0, 0.79],
    [94.0, 332.0, 0.85],
    [199.0, 321.0, 0.91],
    [230.0, 378.0, 0.75],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    gardenTree(canvas);
    canvas.restore();
  }
}

function skyline(canvas: ArtCanvas): void {
  // Three towers and their shared rooftop deck, seen across the bay.
  canvas.drawShape(
    0xff739496,
    "M104 107 L113 84 L119 83 L115 109Z " + "M122 107 L126 84 L132 84 L132 108Z " + "M139 107 L140 83 L146 81 L150 108Z",
  );
  canvas.drawShape(
    0xffa3b7aa,
    "M110 86 L116 86 L111 107 L104 107Z " + "M126 87 L129 87 L127 108 L122 107Z " + "M140 86 L143 86 L145 108 L139 107Z",
  );
  canvas.drawShape(0xff53787c, "M103 80 Q117 81 134 79 Q145 77 151 78 " + "Q150 83 141 85 Q117 88 107 85Z");
  canvas.drawShape(0xffd8c6a7, "M105 80 Q125 81 145 78 L152 78 L149 80 " + "Q128 84 107 83Z");
  // A few rooflines of the downtown blocks farther inland.
  canvas.drawShape(
    0xff779998,
    "M278 88 L278 65 L284 65 L284 60 L291 60 L291 88Z " +
      "M293 88 L293 73 L300 70 L304 73 L304 89Z " +
      "M310 90 L309 78 L318 79 L318 91Z",
  );
  canvas.drawShape(0xffc9d3b4, "M281 68 L284 68 L284 82 L281 82Z M297 76 L299 76 L299 84 L297 84Z");
}

function gardenTree(canvas: ArtCanvas): void {
  canvas.drawShape(0xff797e61, "M-1 3 L-1 -7 L2 -10 L3 3Z");
  canvas.drawShape(
    0xff64936f,
    "M-13 -10 Q-14 -16 -8 -18 Q-7 -23 0 -22 " + "Q5 -25 10 -19 Q16 -19 16 -12 Q15 -7 7 -7 " + "Q3 -3 -2 -7 Q-12 -4 -13 -10Z",
  );
  canvas.drawShape(
    0xff9cb982,
    "M-10 -13 Q-11 -17 -6 -17 Q-4 -22 1 -20 " + "Q6 -21 10 -17 Q6 -14 2 -16 Q-5 -11 -10 -13Z",
  );
}

/** The fountain scene is shared between the map and the earned stamp. */
export function paintSingaporeMerlion(canvas: ArtCanvas): void {
  // The stone quay and a patch of turquoise bay under the fountain jet.
  canvas.drawShape(
    0xff6ea6a7,
    "M7 67 Q20 59 34 63 Q48 68 66 61 Q85 56 105 62 " +
      "Q126 65 137 77 Q142 86 128 91 Q104 97 75 95 " +
      "Q50 94 33 94 Q10 92 4 82 Q0 74 7 67Z",
  );
  canvas.drawShape(
    0xffa6d4cc,
    "M7 74 Q23 65 38 68 Q54 73 76 66 Q98 61 118 71 " +
      "L128 81 Q114 88 87 89 Q64 95 45 89 " +
      "Q24 91 12 86 Q5 82 7 74Z",
  );
  canvas.drawShape(
    0xffa0a69c,
    "M61 76 Q86 73 114 72 Q126 72 137 78 " + "L135 87 Q123 94 99 95 L76 91 L56 86Z",
  );
  canvas.drawShape(
    0xffdcd1b8,
    "M60 76 Q85 73 111 74 Q128 72 136 78 " + "Q126 85 106 88 Q84 87 63 84 L56 82Z",
  );
  // Shallow turquoise and white ribbons keep the water jet distinct at
  // both the map and stamp sizes.
  canvas.drawShape(
    0xff5e9fa8,
    "M64 32 Q49 26 35 38 Q22 49 16 73 L20 78 " + "Q24 56 41 43 Q52 34 63 37Z",
  );
  canvas.drawShape(
    0xffe3eee1,
    "M63 33 Q49 29 36 41 Q23 52 19 75 L21 74 " +
      "Q28 52 41 42 Q53 33 63 35Z " +
      "M11 76 Q18 71 23 76 Q29 75 31 80 " +
      "Q22 78 15 81 L9 80Z",
  );
  canvas.drawShape(
    0xffe3eee1,
    "M7 85 Q17 82 26 85 Q33 86 41 83 " + "Q36 88 26 87 Q15 86 10 88Z " + "M34 76 Q41 74 49 76 Q45 79 36 78Z",
  );
  // Wave-shaped pedestal behind the fish scales.
  canvas.drawShape(
    0xff58858d,
    "M62 75 Q69 70 75 73 Q81 65 89 71 Q96 67 102 71 " + "Q111 69 119 75 L121 82 Q116 86 102 87 " + "Q80 87 62 83Z",
  );
  canvas.drawShape(
    0xffa4ccca,
    "M63 76 Q69 72 75 75 Q81 68 89 73 Q98 69 103 74 " + "Q112 71 118 76 L117 80 Q105 85 86 83 L63 81Z",
  );
  // The stone silhouette combines a lion’s squared muzzle and swept mane
  // with a body that fans out into the sculpted waves.
  canvas.drawShape(
    0xff547882,
    "M58 25 Q64 20 70 20 L74 15 Q80 9 91 9 " +
      "Q104 8 111 17 L110 23 Q116 25 114 34 L111 38 " +
      "Q118 43 113 50 L111 56 Q117 63 111 71 " +
      "Q114 78 108 81 Q95 85 78 80 Q71 77 74 72 " +
      "Q83 59 83 46 L82 39 Q76 43 69 40 " +
      "L63 39 L60 35 L67 34 L59 32 Q54 29 58 25Z",
  );
  canvas.drawShape(
    0xfff7efe1,
    "M59 26 Q65 21 72 21 L76 16 Q82 11 91 11 " +
      "Q102 10 108 17 L107 23 Q112 26 111 33 L108 39 " +
      "Q116 43 110 50 L108 56 Q114 63 108 71 " +
      "Q111 76 107 79 Q95 82 79 78 Q74 75 77 72 " +
      "Q85 59 85 46 L83 36 Q76 42 69 38 L64 37 " +
      "L63 35 L70 34 L65 31 L59 31Z",
  );
  canvas.drawShape(
    0xffabc5c2,
    "M93 15 Q103 12 108 17 L105 23 Q111 28 109 34 " +
      "L105 39 Q112 42 109 48 L106 56 Q112 61 108 68 " +
      "L106 72 Q111 77 106 79 L98 80 Q102 72 99 65 " +
      "Q105 59 100 51 Q105 45 99 39 Q105 34 99 29 " +
      "Q104 24 97 22 L99 18Z " +
      "M83 37 Q91 38 89 48 Q89 61 81 72 " +
      "Q86 76 91 80 Q82 79 77 76 L77 72 Q85 55 85 46Z " +
      "M67 34 Q76 35 81 29 Q80 37 73 39 L65 37Z",
  );
  canvas.drawShape(
    0xff78999d,
    "M87 17 Q96 14 99 18 Q91 18 87 23 Q86 20 87 17Z " +
      "M94 26 Q99 23 103 26 Q97 27 94 33Z " +
      "M93 35 Q98 31 101 34 Q96 36 94 41Z " +
      "M92 45 Q98 40 101 43 Q95 46 94 50Z " +
      "M89 53 Q92 52 96 56 Q100 51 104 53 " +
      "Q101 55 96 59 Q92 56 89 55Z " +
      "M86 61 Q91 60 94 65 Q99 61 104 63 " +
      "Q101 65 94 68 Q90 64 85 64Z " +
      "M83 69 Q88 69 92 74 Q97 70 102 72 " +
      "Q97 74 92 77 Q88 73 82 72Z",
  );
  canvas.drawShape(0xff48676d, "M60 26 L65 25 L64 28 L60 28Z " + "M72 23 Q77 20 81 23 Q79 27 75 26Z");
}

export const singaporeScenery: IslandScenery = {
  shallows: paintSingaporeShallows,
  ground: paintSingaporeLand,
  landmark: (canvas) => paintSingaporeMerlion(canvas),
};
