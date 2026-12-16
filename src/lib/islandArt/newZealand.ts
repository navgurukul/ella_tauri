/**
 * New Zealand's scenery, from Ella Mobile's `new_zealand_scenery.dart`,
 * shape for shape. Map points, as its shoreline.
 */

import { rect, type ArtPath, type Rect } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

export function paintNewZealandShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [22.0, 0x70a0cbd3],
    [12.0, 0xbe9ac9d2],
    [4.5, 0xeaf2f4e2],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xbcecf8f5,
    "M333 79 Q325 87 335 93 Q324 89 329 82Z " +
      "M66 176 Q76 177 83 183 Q73 181 66 176Z " +
      "M256 180 Q274 180 288 170 Q279 181 263 182Z " +
      "M306 288 Q295 295 292 305 Q291 295 306 288Z " +
      "M45 353 Q49 345 58 345 L54 349Z " +
      "M76 400 Q82 404 88 400 Q85 406 76 403Z",
  );
}

export function paintNewZealandLand(canvas: ArtCanvas): void {
  // North Island pasture, forest headlands and the dark rim of its coast.
  canvas.drawShape(
    0xff89ad77,
    "M160 24 Q191 8 218 21 Q245 37 262 34 Q284 32 300 52 " +
      "Q311 65 300 81 Q291 95 309 103 Q326 111 320 127 " +
      "Q314 140 287 144 Q260 148 250 161 Q240 173 221 162 " +
      "Q208 153 196 149 Q172 143 149 160 Q131 175 113 165 " +
      "Q95 158 80 160 Q59 157 59 141 Q61 131 82 127 " +
      "Q103 124 111 106 Q118 91 134 87 Q151 83 148 65 " +
      "Q145 53 159 43Z",
  );
  canvas.drawShape(
    0xff648f6d,
    "M168 32 Q183 18 204 20 Q226 24 238 42 Q249 57 275 52 " +
      "Q287 52 296 63 Q289 75 273 75 Q249 76 236 63 " +
      "Q220 52 202 55 Q181 58 168 48Z " +
      "M276 82 Q297 82 308 98 Q307 103 320 111 " +
      "Q329 121 317 131 Q306 133 299 125 Q292 116 278 116 " +
      "Q264 110 269 98Z " +
      "M215 133 Q231 126 245 135 Q253 143 247 151 " +
      "Q237 156 227 150 Q217 147 215 133Z",
  );
  canvas.drawShape(
    0xffa8bf7d,
    "M150 84 Q163 66 184 70 Q207 74 212 94 Q214 107 196 117 " +
      "Q182 126 190 140 Q178 151 161 147 Q143 142 129 153 " +
      "Q111 165 104 150 Q95 138 107 126 Q118 116 124 104 " +
      "Q129 94 150 84Z " +
      "M248 71 Q255 75 268 71 Q262 81 252 80Z " +
      "M313 135 Q322 135 329 126 Q326 138 313 140Z",
  );
  // On the South Island, cool foothills rise into the Southern Alps.
  canvas.drawShape(
    0xff89af89,
    "M224 198 Q243 195 253 211 Q261 220 275 217 " +
      "Q290 222 279 237 Q276 248 292 253 Q300 270 281 282 " +
      "Q267 291 264 305 Q264 320 247 332 Q232 343 241 359 " +
      "Q250 379 229 395 Q220 403 221 420 Q214 436 191 437 " +
      "Q173 434 163 427 Q151 422 137 424 Q121 423 115 410 " +
      "Q105 392 102 375 Q100 362 85 357 Q66 351 76 336 " +
      "Q84 323 101 317 Q114 311 115 296 Q115 277 135 265 " +
      "Q154 253 159 238 Q165 224 186 220 Q204 215 224 198Z",
  );
  canvas.drawShape(
    0xffbcc58a,
    "M225 225 Q243 214 261 224 Q273 232 274 251 " +
      "Q276 270 259 286 Q249 297 249 317 Q235 326 221 320 " +
      "Q206 313 209 297 Q210 285 198 276 Q186 262 200 246Z " +
      "M181 340 Q204 329 217 341 Q229 353 218 367 " +
      "Q207 377 211 391 Q212 403 199 411 Q180 421 166 407 " +
      "Q156 394 161 378 Q166 369 160 361 Q163 350 181 340Z",
  );
  canvas.drawShape(
    0xff678e89,
    "M151 252 L165 236 L179 246 L193 233 L203 249 L192 267 " +
      "Q180 284 164 279 L146 284 L132 275Z " +
      "M81 339 L105 312 L119 299 L132 307 L153 280 L173 302 " +
      "L189 311 L178 333 L160 347 L144 347 L129 360 L103 355Z " +
      "M99 370 L117 351 L131 373 L148 361 L162 380 L148 396 " +
      "L132 400 L111 393Z",
  );
  canvas.drawShape(
    0xff51777c,
    "M165 236 L179 246 L193 233 L203 249 L190 264 L194 251 " +
      "L181 254 L174 263 L166 252 L154 260Z " +
      "M119 299 L132 307 L153 280 L173 302 L189 311 L178 333 " +
      "L164 338 L171 323 L154 316 L151 305 L143 322 L146 333 " +
      "L130 346 L122 329 L108 333Z " +
      "M117 351 L131 373 L148 361 L162 380 L151 391 L147 379 " +
      "L132 390 L122 377 L109 378Z",
  );
  canvas.drawShape(
    0xfff2f3de,
    "M152 253 L165 236 L179 246 L193 233 L203 249 L194 247 " +
      "L188 252 L181 250 L174 257 L167 249Z " +
      "M105 315 L119 299 L132 307 L153 280 L173 302 L183 308 " +
      "L167 307 L162 316 L152 302 L143 310 L136 320 L127 313 " +
      "L119 322 L115 314Z " +
      "M105 367 L117 351 L131 373 L148 361 L157 373 L149 371 " +
      "L142 377 L132 379 L120 368 L114 372Z",
  );
  // Water threads out of the fjords and rests between the hills.
  canvas.drawShape(
    0xff80b7b4,
    "M49 339 Q62 328 74 331 L87 326 L83 333 L70 340 L54 344Z " +
      "M62 372 L82 360 L102 357 L97 363 L82 367 L70 375Z " +
      "M121 407 Q130 395 143 396 Q148 397 151 402 " +
      "Q146 409 136 408 Q128 405 121 407Z " +
      "M225 298 Q227 289 242 284 L252 278 L248 286 L239 290 " +
      "L232 300 L223 304Z",
  );
  for (const [x, y, scale] of [
    [246.0, 269.0, 0.6],
    [273.0, 259.0, 0.47],
    [221.0, 338.0, 0.58],
    [235.0, 372.0, 0.5],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    sheep(canvas);
    canvas.restore();
  }
}

/** A ferry marks the trail between the two islands. */
export function paintNewZealandFerry(canvas: ArtCanvas, crossing: Rect): void {
  canvas.save();
  const [cx, cy] = rect.center(crossing);
  canvas.translate(cx, cy);
  canvas.scale(1, 0.76);
  canvas.drawShape(
    0xa3f1fcf6,
    "M-8 -6 Q-11 0 -9 7 L-11 11 L-14 10 L-12 1Z " +
      "M8 -5 Q11 -1 10 6 L13 10 L15 8 L13 1Z " +
      "M-4 11 L-8 15 L-5 15 L0 12 L6 16 L9 16 L5 11Z",
  );
  canvas.drawShape(0xff4f7980, "M-6 -6 Q-4 -12 0 -14 Q5 -12 7 -6 L7 8 " + "Q6 12 0 12 Q-6 12 -7 9Z");
  canvas.drawShape(0xfff8f1d9, "M-5 -6 Q-3 -10 0 -12 Q4 -10 5 -6 L5 7 " + "Q3 9 0 9 Q-3 9 -5 7Z");
  canvas.drawShape(0xff6fa1a0, "M-4 -4 Q0 -7 4 -4 L4 -2 L-4 -2Z " + "M-4 4 L4 4 L4 6 L-4 6Z");
  canvas.drawRect(rect.ltwh(-1.5, -1, 3, 4), { color: 0xffcb795a });
  canvas.restore();
}

/** The same kiwi and sheep appear on the map and earned stamp. */
export function paintNewZealandKiwi(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffa6bf79,
    "M3 68 Q21 51 40 56 Q60 63 75 56 " +
      "Q94 48 112 56 Q126 61 127 73 Q121 84 102 87 " +
      "Q68 93 31 87 Q12 86 3 78Z",
  );
  canvas.drawShape(0xffd0d79a, "M6 75 Q25 79 47 76 Q68 75 88 72 Q66 86 41 84 " + "Q18 84 6 75Z");
  canvas.save();
  canvas.translate(103, 67);
  canvas.scale(0.94);
  sheep(canvas);
  canvas.restore();
  canvas.drawShape(0xff868a5e, "M17 76 Q23 69 45 69 Q62 69 70 75 Q68 82 49 82 " + "Q29 84 17 76Z");
  // The feet sit under a rounded back; the bill dips towards the grass.
  canvas.drawShape(
    0xff795e49,
    "M32 63 L41 62 L40 70 L45 73 Q46 76 42 76 L36 75 " +
      "L31 76 L26 75 L26 73 L33 71Z " +
      "M49 63 L56 61 L55 72 L61 75 L61 78 L55 77 L53 79 " +
      "L49 77 L43 77 L44 74 L49 72Z",
  );
  canvas.drawShape(
    0xff645144,
    "M10 49 Q13 30 29 24 Q42 18 55 24 Q61 26 66 29 " +
      "Q70 28 75 33 Q81 40 77 48 Q74 54 66 56 " +
      "Q64 64 56 68 Q44 73 27 68 Q11 64 10 57Z",
  );
  canvas.drawShape(
    0xff927553,
    "M14 49 Q17 33 33 27 Q43 23 54 28 Q60 31 66 33 " +
      "Q71 31 75 36 Q78 40 74 46 Q71 51 64 52 " +
      "Q60 58 53 63 Q42 67 29 64 Q15 60 14 53Z",
  );
  canvas.drawShape(
    0xffae8d63,
    "M19 44 Q28 29 43 29 Q51 29 56 35 Q48 34 44 38 " +
      "Q31 38 19 44Z " +
      "M21 49 Q27 43 36 42 L32 47 Q25 47 21 49Z " +
      "M33 54 Q39 47 47 49 L45 52Z " +
      "M45 59 Q50 53 55 54 L51 58Z " +
      "M62 38 Q66 34 71 37 L68 39Z",
  );
  canvas.drawShape(
    0xff674b42,
    "M19 54 Q26 58 31 58 L34 61 Q26 61 19 54Z " +
      "M37 62 Q44 60 49 60 L46 64Z " +
      "M68 39 Q71 37 73 40 Q73 44 70 43 Q68 42 68 39Z",
  );
  canvas.drawShape(0xffe0be89, "M74 43 Q86 46 92 57 Q97 66 95 72 " + "Q90 63 86 59 Q81 54 71 49Z");
  canvas.drawShape(
    0xffac8d65,
    "M71 49 Q81 53 87 60 L93 70 L95 73 Q94 66 89 59 " + "Q85 52 75 47Z M91 65 L93 65 L94 68 L92 68Z",
  );
  canvas.drawShape(
    0xff547550,
    "M9 76 Q7 66 1 62 Q8 63 11 69 Q12 60 17 57 " + "Q14 64 14 70 Q18 66 23 68 Q18 69 16 77Z",
  );
}

function sheep(canvas: ArtCanvas): void {
  canvas.drawShape(0xff7b9564, "M-17 8 Q-8 3 9 6 Q21 7 19 11 Q11 14 -8 12Z");
  canvas.drawShape(
    0xff5b5c55,
    "M-11 1 L-7 1 L-8 11 L-11 11Z M-5 2 L-2 2 L-3 10 L-6 10Z " + "M7 1 L11 1 L10 11 L7 11Z M12 0 L15 1 L14 9 L11 9Z",
  );
  canvas.drawShape(
    0xffcfcca7,
    "M-17 -4 Q-20 -10 -13 -11 Q-11 -16 -6 -15 " +
      "Q-1 -19 4 -15 Q9 -16 12 -11 Q17 -11 17 -5 " +
      "Q21 0 15 4 Q13 8 6 5 Q2 9 -3 6 Q-10 8 -13 3 " +
      "Q-18 3 -17 -4Z",
  );
  canvas.drawShape(
    0xfff6ebcf,
    "M-16 -6 Q-17 -9 -12 -9 Q-12 -14 -6 -13 Q0 -17 4 -13 " +
      "Q10 -14 11 -9 Q16 -9 15 -4 Q12 1 5 1 " +
      "Q0 4 -5 0 Q-13 3 -16 -6Z",
  );
  canvas.drawShape(
    0xff5e6057,
    "M12 -10 Q15 -13 18 -10 L23 -12 L21 -8 Q24 -4 21 0 " + "Q17 3 14 -1 Q13 -3 12 -7 L8 -8 L9 -10Z",
  );
  canvas.drawCircle([18, -6], 1, { color: 0xfff3deba });
}

export const newZealandScenery: IslandScenery = {
  shallows: paintNewZealandShallows,
  ground: paintNewZealandLand,
  landmark: (canvas, bounds) => {
    canvas.scale((bounds.right - bounds.left) / 128);
    paintNewZealandKiwi(canvas);
  },
  footbridge: paintNewZealandFerry,
};
